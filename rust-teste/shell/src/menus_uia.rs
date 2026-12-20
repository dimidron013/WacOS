//! Menus WinUI/XAML. O aplicativo conserva o foco, o desenho dos comandos e
//! todo o input. Só realçamos um popup separado que ainda esteja sob o menu.
//! Não há uma segunda sessão modal nem uma tecla Esc a simular na saída.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::time::{Duration, Instant};

use comum::windows::core::*;
use comum::windows::Win32::Foundation::*;
use comum::windows::Win32::System::Com::*;
use comum::windows::Win32::UI::Accessibility::*;
use comum::windows::Win32::UI::HiDpi::GetDpiForWindow;
use comum::windows::Win32::UI::WindowsAndMessaging::*;
use comum::{col, rf, rr};

use crate::{liquid, log, shell, ui};

static INICIADO: AtomicBool = AtomicBool::new(false);
static GERACAO: AtomicU64 = AtomicU64::new(0);

pub fn ligado() -> bool {
    shell::setting("menus_uia", "1") != "0" && shell::setting("menus_mac", "1") != "0" && !liquid::leopard()
}

// Os elementos da UI Automation passam entre threads do mesmo MTA.
struct Pedido {
    menu: IUIAutomationElement,
    frente: isize,
    geracao: u64,
    inicio: Instant,
}
unsafe impl Send for Pedido {}

#[implement(IUIAutomationEventHandler)]
struct Ouvinte(SyncSender<Pedido>);

impl IUIAutomationEventHandler_Impl for Ouvinte_Impl {
    fn HandleAutomationEvent(&self, sender: Option<&IUIAutomationElement>, evento: UIA_EVENT_ID) -> Result<()> {
        let geracao = GERACAO.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
        if evento == UIA_MenuOpenedEventId && ligado() {
            if let Some(menu) = sender {
                let frente = unsafe { GetForegroundWindow() }.0 as isize;
                // Um provedor lento não deve bloquear o aviso nem criar uma thread por evento.
                let _ = self.0.try_send(Pedido { menu: menu.clone(), frente, geracao, inicio: Instant::now() });
            }
        }
        Ok(())
    }
}

pub fn iniciar() {
    if INICIADO.swap(true, Ordering::SeqCst) {
        return;
    }
    let _ = std::thread::Builder::new().name("menus-uia".into()).spawn(|| unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return;
        }
        let Ok(uia) = CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER) else { return };
        let Ok(raiz) = uia.GetRootElement() else { return };
        let (tx, rx) = sync_channel(2);
        let h: IUIAutomationEventHandler = Ouvinte(tx).into();
        if uia.AddAutomationEventHandler(UIA_MenuOpenedEventId, &raiz, TreeScope_Subtree, None, &h).is_err() {
            log!("menus_uia: a UI Automation não deixou ouvir os menus");
            return;
        }
        // Nem todo provedor anuncia o fechamento. Conferimos a janela também.
        let _ = uia.AddAutomationEventHandler(UIA_MenuClosedEventId, &raiz, TreeScope_Subtree, None, &h);
        log!("menus_uia: ouvindo os menus WinUI/XAML (sem ativar)");
        while let Ok(p) = rx.recv() {
            if !p.atual() { continue; }
            let Ok(pid) = p.menu.CurrentProcessId() else { continue };
            if pid <= 0 || pid as u32 == std::process::id() { continue; }
            let Ok(fw) = p.menu.CurrentFrameworkId() else { continue };
            if !candidato(&fw.to_string(), p.menu.CurrentControlType().ok()) { continue; }
            if let Some(menu) = identifica(&uia, &p, pid as u32) {
                shell::na_interface(Box::new(move || mostra(menu)));
            } else if p.atual() {
                log!("menus_uia: pid={pid} nativo");
            }
        }
    });
}

fn candidato(fw: &str, tipo: Option<UIA_CONTROLTYPE_ID>) -> bool {
    tipo == Some(UIA_MenuControlTypeId) && !fw.is_empty()
        && !["Win32", "Chrome", "Gecko"].iter().any(|s| fw.eq_ignore_ascii_case(s))
}

// Candidatos e previsões também emitem MenuOpened. O provedor pode estar
// dentro do editor; a identidade do processo não identifica o painel.
// https://learn.microsoft.com/windows/apps/develop/input/input-method-editor-requirements#ime-accessibility
fn painel_ime(id: &str, classe: &str) -> bool {
    matches!(id, "IME_Candidate_Window" | "IME_Prediction_Window")
        || matches!(classe, "IME" | "MSCTFIME UI")
        || classe.starts_with("Microsoft.IME.")
}

fn vigente(geracao: u64, atual: u64, frente: isize, ativa: isize) -> bool {
    geracao == atual && frente != 0 && frente == ativa
}

impl Pedido {
    fn atual(&self) -> bool {
        self.inicio.elapsed() < Duration::from_secs(1)
            && vigente(self.geracao, GERACAO.load(Ordering::SeqCst), self.frente, unsafe { GetForegroundWindow() }.0 as isize)
    }
}

fn tamanho(r: RECT) -> Option<(i32, i32)> {
    let (w, h) = (r.right.checked_sub(r.left)?, r.bottom.checked_sub(r.top)?);
    ((32..=4096).contains(&w) && (12..=4096).contains(&h) && w * h <= 4_194_304).then_some((w, h))
}

fn contem(r: RECT, item: RECT) -> bool {
    r.left <= item.left && item.left < item.right && item.right <= r.right
        && r.top <= item.top && item.top < item.bottom && item.bottom <= r.bottom
}

// A moldura invisível de um popup pode incluir a sombra. Uma janela
// muito maior que o elemento provavelmente é a janela do aplicativo.
fn limites(menu: RECT, janela: RECT) -> bool {
    let (Some((w, h)), Some((jw, jh))) = (tamanho(menu), tamanho(janela)) else { return false };
    contem(janela, menu) && jw - w <= 128 && jh - h <= 128
}

struct Menu {
    geracao: u64,
    frente: isize,
    popup: isize,
    pid: u32,
    janela: RECT,
    area: RECT,
    linhas: Vec<RECT>,
}

impl Menu {
    unsafe fn valido(&self) -> bool {
        let pop = HWND(self.popup as _);
        let frente = GetForegroundWindow();
        let mut pid = 0;
        let mut r = RECT::default();
        vigente(self.geracao, GERACAO.load(Ordering::SeqCst), self.frente, frente.0 as isize)
            && pop != frente && IsWindowVisible(pop).as_bool() && !IsIconic(frente).as_bool()
            && GetWindowThreadProcessId(pop, Some(&mut pid)) != 0 && pid == self.pid
            && GetWindowRect(pop, &mut r).is_ok() && r == self.janela
    }

    fn alvo(&self, p: POINT) -> Option<usize> {
        self.linhas.iter().position(|r| r.left <= p.x && p.x < r.right && r.top <= p.y && p.y < r.bottom)
    }
}

unsafe fn identifica(uia: &IUIAutomation, p: &Pedido, pid: u32) -> Option<Menu> {
    let id = p.menu.CurrentAutomationId().ok()?;
    let classe = p.menu.CurrentClassName().ok()?;
    if painel_ime(&id.to_string(), &classe.to_string()) || !p.atual() { return None; }
    let area = p.menu.CurrentBoundingRectangle().ok()?;
    let (w, h) = tamanho(area)?;
    let centro = POINT { x: area.left + w / 2, y: area.top + h / 2 };
    let pop = GetAncestor(WindowFromPoint(centro), GA_ROOT);
    let frente = HWND(p.frente as _);
    if pop.0.is_null() || pop == frente || !p.atual() || GetWindowLongW(pop, GWL_STYLE) as u32 & WS_POPUP.0 == 0 {
        return None;
    }
    // A classe do elemento UIA pode ser genérica mesmo num popup do IME.
    if painel_ime("", &shell::class_name(pop)) { return None; }
    let mut dono = 0;
    GetWindowThreadProcessId(frente, Some(&mut dono));
    if dono != pid && GetAncestor(pop, GA_ROOTOWNER) != GetAncestor(frente, GA_ROOTOWNER) {
        return None;
    }
    let mut janela = RECT::default();
    GetWindowRect(pop, &mut janela).ok()?;
    let mut menu = Menu { geracao: p.geracao, frente: p.frente, popup: pop.0 as isize, pid, janela, area, linhas: Vec::new() };
    if !limites(area, janela) || !menu.valido() || shell::native_for(pop, "native_menu_apps") { return None; }

    // Não expandir submenus, ler rótulos ou acionar controles para descobrir o layout.
    let cond = uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_MenuItemControlTypeId.0)).ok()?;
    let itens = p.menu.FindAll(TreeScope_Descendants, &cond).ok()?;
    let total = itens.Length().ok()?;
    if !(1..=64).contains(&total) { return None; }
    let mut fim = area.top;
    for i in 0..total {
        if !p.atual() { return None; }
        let item = itens.GetElement(i).ok()?;
        let r = item.CurrentBoundingRectangle().ok()?;
        if !contem(area, r) || r.top < fim || r.right - r.left < 24 || r.bottom - r.top < 8 { return None; }
        fim = r.bottom;
        if item.CurrentIsEnabled().ok()?.as_bool() { menu.linhas.push(r); }
    }
    (p.atual() && !menu.linhas.is_empty()).then_some(menu)
}

const ESTILO: WINDOW_EX_STYLE = WINDOW_EX_STYLE(WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0 | WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0);
struct Realce {
    menu: Menu,
    tela: ui::Surface,
    alvo: Option<usize>,
}
thread_local! {
    static ATUAL: RefCell<Option<Realce>> = const { RefCell::new(None) };
}

impl Drop for Realce {
    fn drop(&mut self) {
        unsafe {
            let _ = KillTimer(self.tela.hwnd, 1);
            let _ = DestroyWindow(self.tela.hwnd);
        }
        ui::free(&mut self.tela);
    }
}

impl Realce {
    unsafe fn pinta(&mut self, primeiro: bool) -> bool {
        let mut cursor = POINT::default();
        let alvo = GetCursorPos(&mut cursor).ok().and_then(|_| self.menu.alvo(cursor));
        if !primeiro && self.alvo == alvo { return true; }
        self.alvo = alvo;
        let a = self.menu.area;
        let Some((w, h)) = tamanho(a) else { return false };
        let Some(rt) = ui::begin(&mut self.tela, w, h, 1.0) else { return false };
        let sc = GetDpiForWindow(HWND(self.menu.popup as _)).max(96) as f32 / 96.0;
        let cor = if ui::dark() { col(1.0, 1.0, 1.0, 0.21) } else { col(0.0, 0.0, 0.0, 0.14) };
        let Ok(br) = rt.CreateSolidColorBrush(&cor, None) else {
            let _ = rt.EndDraw(None, None);
            return false;
        };
        let raio = if liquid::on() { 12.0 } else { 6.0 } * sc;
        rt.DrawRoundedRectangle(&rr(rf(0.5, 0.5, w as f32 - 0.5, h as f32 - 0.5), raio, raio), &br, 1.0, None);
        if let Some(i) = alvo {
            let r = self.menu.linhas[i];
            let mut tinta = ui::accent();
            tinta.a = 0.19;
            br.SetColor(&tinta);
            let rect = rf((r.left - a.left) as f32 + 2.0 * sc, (r.top - a.top) as f32 + 1.0,
                          (r.right - a.left) as f32 - 2.0 * sc, (r.bottom - a.top) as f32 - 1.0);
            rt.FillRoundedRectangle(&rr(rect, 5.0 * sc, 5.0 * sc), &br);
        }
        ui::end(&mut self.tela, true, POINT { x: a.left, y: a.top });
        self.tela.rt.is_some()
    }
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_TIMER => {
            if let Some(mut camada) = ATUAL.take() {
                if camada.tela.hwnd != h || (camada.menu.valido() && camada.pinta(false)) {
                    ATUAL.set(Some(camada));
                }
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}

unsafe fn cria_camada(menu: Menu) -> Option<Realce> {
    let classe = w!("WacOSMenuUIA");
    let hi = shell::inst();
    RegisterClassW(&WNDCLASSW { hInstance: hi, lpfnWndProc: Some(proc), lpszClassName: classe, ..Default::default() });
    let h = CreateWindowExW(ESTILO, classe, w!(""), WS_POPUP, 0, 0, 1, 1, None, None, hi, None).ok()?;
    Some(Realce { menu, tela: ui::Surface { hwnd: h, ..Default::default() }, alvo: None })
}

unsafe fn mostra(menu: Menu) {
    if !menu.valido() || !ligado() { return; }
    drop(ATUAL.take());
    let Some(mut camada) = cria_camada(menu) else { return };
    let h = camada.tela.hwnd;
    if !camada.pinta(true) || !camada.menu.valido() || SetTimer(h, 1, 33, None) == 0 { return; }
    if SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW).is_err() { return; }
    log!("menus_uia: pid={} realce passivo", camada.menu.pid);
    ATUAL.set(Some(camada));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exclui_candidatos_e_previsoes_inclusive_no_editor() {
        for id in ["IME_Candidate_Window", "IME_Prediction_Window"] {
            assert!(painel_ime(id, "Popup"));
            assert!(painel_ime(id, ""));
        }
        for classe in ["IME", "MSCTFIME UI", "Microsoft.IME.UIManager.CandidateWindow.Host", "Microsoft.IME.CandidateWindow.View"] {
            assert!(painel_ime("", classe));
        }
    }

    #[test]
    fn mantem_menus_comuns_sem_buscar_substring_ime() {
        for classe in ["TimePickerFlyout", "MenuFlyout", "XamlExplorerHostIslandWindow", "CandidateMenu", "Popup", ""] {
            assert!(!painel_ime("", classe));
        }
        assert!(!painel_ime("IME_Candidate_Window_Extended", "MenuFlyout"));
    }

    #[test]
    fn somente_menus() {
        for fw in ["XAML", "WinUI", "WPF", "Outro"] {
            assert!(candidato(fw, Some(UIA_MenuControlTypeId)));
            assert!(!candidato(fw, Some(UIA_ListControlTypeId)));
            assert!(!candidato(fw, Some(UIA_ButtonControlTypeId)));
            assert!(!candidato(fw, None));
        }
        for fw in ["win32", "Chrome", "Gecko", ""] {
            assert!(!candidato(fw, Some(UIA_MenuControlTypeId)));
        }
    }

    #[test]
    fn camada_sem_ativacao_e_sem_captura() {
        assert!(ESTILO.contains(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW));
        assert!(!ESTILO.contains(WS_EX_APPWINDOW));
    }

    #[test]
    fn descarta_ao_fechar_trocar_ou_perder_foco() {
        assert!(vigente(8, 8, 12, 12));
        assert!(!vigente(8, 9, 12, 12));
        assert!(!vigente(8, 8, 12, 11));
        assert!(!vigente(8, 8, 0, 0));
        assert!(!vigente(8, 8, 12, 0));
    }

    fn rect(l: i32, t: i32, r: i32, b: i32) -> RECT {
        RECT { left: l, top: t, right: r, bottom: b }
    }

    #[test]
    fn rejeita_janela_inteira_ou_geometria_invalida() {
        let menu = rect(-990, -100, -640, 242);
        assert!(limites(menu, menu));
        assert!(limites(menu, rect(-1010, -120, -620, 262)));
        assert!(!limites(menu, rect(-1920, -500, 0, 580)));
        assert!(!limites(menu, rect(-988, -100, -640, 242)));
        for r in [RECT::default(), rect(i32::MIN, 0, i32::MAX, 50), rect(0, 0, 4096, 4096), rect(10, 5, 0, 0)] {
            assert_eq!(tamanho(r), None);
        }
    }

    #[test]
    fn realce_nas_coordenadas_originais() {
        let area = rect(-370, 30, -110, 150);
        let m = Menu { geracao: 1, frente: 12, popup: 22, pid: 3, janela: area, area,
            linhas: vec![rect(-368, 32, -112, 70), rect(-368, 90, -112, 148)] };
        assert_eq!(m.alvo(POINT { x: -250, y: 32 }), Some(0));
        assert_eq!(m.alvo(POINT { x: -250, y: 70 }), None);
        assert_eq!(m.alvo(POINT { x: -250, y: 90 }), Some(1));
        assert_eq!(m.alvo(POINT { x: -112, y: 100 }), None);
    }

    #[test]
    #[ignore = "requer um desktop; executar em processo isolado"]
    fn ciclo_de_vida_sem_foco() {
        use comum::windows::Win32::System::Threading::{GetCurrentProcess, GetGuiResources, GR_GDIOBJECTS, GR_USEROBJECTS};
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            assert!(comum::app2d::init());
            let recursos = || (GetGuiResources(GetCurrentProcess(), GR_USEROBJECTS), GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS));
            let ciclo = || {
                let area = rect(100, 100, 360, 250);
                let menu = Menu { geracao: 1, frente: 0, popup: 0, pid: 0, janela: area, area, linhas: vec![area] };
                let mut c = cria_camada(menu).unwrap();
                let h = c.tela.hwnd;
                assert!(c.pinta(true));
                assert!(!IsWindowVisible(h).as_bool());
                assert_eq!(SendMessageW(h, WM_NCHITTEST, WPARAM(0), LPARAM(0)), LRESULT(HTTRANSPARENT as isize));
                assert_eq!(SendMessageW(h, WM_MOUSEACTIVATE, WPARAM(0), LPARAM(0)), LRESULT(MA_NOACTIVATE as isize));
                assert_ne!(SetTimer(h, 1, 33, None), 0);
                ATUAL.set(Some(c));
                SendMessageW(h, WM_TIMER, WPARAM(1), LPARAM(0));
                assert!(!IsWindow(h).as_bool());
                assert!(ATUAL.take().is_none());
            };
            ciclo();
            let antes = recursos();
            for _ in 0..30 { ciclo(); }
            let depois = recursos();
            println!("USER/GDI: {antes:?} -> {depois:?}");
            assert_eq!(antes, depois);
        }
    }
}
