//! Gaveta da barra: ícones na grade, nomes nas dicas. As opções ficam no clique direito da seta.
use super::*;
use crate::{anim, dica, win_painel};
use comum::windows::Win32::UI::Controls::WM_MOUSELEAVE;
use comum::windows::Win32::System::LibraryLoader::GetModuleHandleW;

const CEL: f32 = 40.0;
const ICONE: f32 = 24.0;
const M: f32 = 8.0;
const WM_QUADRO: u32 = WM_APP + 213;
const T_MENU: usize = 0x424D;

pub(super) fn disponivel(t: &TrayIcon) -> bool {
    !t.hidden && !t.icon.0.is_null() && !tray::is_privacy(t)
}

pub(super) fn nome(t: &TrayIcon) -> String {
    let n = tray_key(t);
    if n.is_empty() { tr("(sem nome)") } else { n }
}

// O índice pode mudar entre abrir o painel e soltar o botão. Não encaminhar o clique
// ao vizinho se o app saiu, nem guardar o HICON, que o Shell pode já ter destruído.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Chave(HWND, u32, GUID);
impl Chave {
    pub(super) fn de(t: &TrayIcon) -> Self {
        Self(t.hwnd, t.uid, t.guid)
    }

    pub(super) fn indice(self, lista: &[TrayIcon]) -> Option<usize> {
        lista.iter().position(|t| self == Self::de(t) && disponivel(t))
    }
}

struct Celula {
    chave: Chave,
    nome: String,
    img: ui::Img,
}

#[derive(Default, Clone, Copy)]
struct Grade {
    colunas: usize,
    linhas: usize,
    total: usize,
    topo: usize,
}

impl Grade {
    fn nova(n: usize, largura: f32, altura: f32) -> Self {
        let cabem = |d: f32| ((d - 2.0 * M) / CEL).floor().max(1.0) as usize;
        let colunas = match n {
            0..=4 => n.max(1),
            5..=6 | 9 => 3,
            7..=12 | 16 => 4,
            13..=25 => 5,
            _ => 6,
        }.min(cabem(largura));
        let linhas = n.div_ceil(colunas).min(cabem(altura)).min(8);
        Self { colunas, linhas, total: n, topo: 0 }
    }
    fn dimensoes(self) -> (f32, f32) {
        (self.colunas as f32 * CEL + 2.0 * M, self.linhas as f32 * CEL + 2.0 * M)
    }
    fn max_topo(self) -> usize {
        self.total.div_ceil(self.colunas) - self.linhas
    }
    fn visiveis(self) -> std::ops::Range<usize> {
        self.topo * self.colunas..((self.topo + self.linhas) * self.colunas).min(self.total)
    }
    fn centro(self, i: usize) -> (f32, f32) {
        let meio = |n: usize| M + (n as f32 + 0.5) * CEL;
        (meio(i % self.colunas), meio(i / self.colunas - self.topo))
    }
    fn alvo(self, x: f32, y: f32) -> Option<usize> {
        let (w, h) = self.dimensoes();
        if x < M || y < M || x >= w - M || y >= h - M {
            return None;
        }
        let i = (self.topo + ((y - M) / CEL) as usize) * self.colunas + ((x - M) / CEL) as usize;
        (i < self.total).then_some(i)
    }
    fn mover(&mut self, atual: Option<usize>, tecla: VIRTUAL_KEY) -> Option<usize> {
        let fim = self.total.checked_sub(1)?;
        let i = match (atual, tecla) {
            (_, VK_HOME) => 0,
            (_, VK_END) => fim,
            (None, VK_LEFT | VK_UP) => self.visiveis().end - 1,
            (None, _) => self.visiveis().start,
            (Some(i), VK_LEFT) => i.saturating_sub(1),
            (Some(i), VK_RIGHT) => (i + 1).min(fim),
            (Some(i), VK_UP) => i.saturating_sub(self.colunas),
            (Some(i), VK_DOWN) => (i + self.colunas).min(fim),
            _ => return atual,
        };
        let linha = i / self.colunas;
        self.topo = self.topo.min(linha).max((linha + 1).saturating_sub(self.linhas));
        Some(i)
    }
}

// SetForegroundWindow desativa a gaveta antes de o app receber o clique.
// Só o fim do menu raiz encerra a espera, nunca o de um submenu.
#[derive(Clone, Copy)]
struct MenuApp {
    pid: u32,
    inicio: u32,
    raiz: Option<(HWND, u32)>,
    externo: bool,
}

impl MenuApp {
    fn novo(pid: u32, inicio: u32) -> Self {
        Self { pid, inicio, raiz: None, externo: false }
    }

    fn abrir(&mut self, pid: u32, h: HWND, thread: u32) -> bool {
        if self.pid != pid || self.raiz.is_some() { return false; }
        self.raiz = Some((h, thread));
        true
    }

    fn terminou(self, janela: Option<HWND>, thread: u32) -> bool {
        self.raiz.is_some_and(|(h, dono)| match janela {
            Some(w) => w == h,
            None => dono != 0 && thread == dono,
        })
    }

    fn aguardar(&mut self, agora: u32, ativo: bool) -> bool {
        if ativo { self.externo = true; }
        ativo || (!self.externo && agora.wrapping_sub(self.inicio) < 1000)
    }
}

#[derive(Default)]
struct Painel {
    g: som::Glass,
    barra: HWND,
    aberto: bool,
    inicio: f64,
    fechado: Option<u32>,
    grade: Grade,
    escala: f32,
    acima: bool,
    itens: Vec<Celula>,
    destaque: Option<usize>,
    pressionado: Option<(usize, bool)>,
    menu: Option<MenuApp>,
    roda: i32,
}
static PAINEL: Global<Option<Painel>> = Global::new(None);
fn painel() -> &'static mut Painel {
    PAINEL.get().get_or_insert_with(Painel::default)
}

pub(super) fn aberta_em(barra: HWND) -> bool {
    let p = painel();
    p.aberto && p.barra == barra
}

pub(super) fn fechar() {
    if !painel().aberto { return; }
    painel().aberto = false;
    if painel().menu.take().is_some() {
        unsafe { let _ = KillTimer(painel().g.wnd, T_MENU); }
        log!("bandeja: fechando a grade após o menu");
    }
    painel().fechado = Some(unsafe { GetTickCount() });
    painel().itens.clear();
    painel().destaque = None;
    painel().pressionado = None;
    dica::esconde();
    ui::frame_clock(painel().g.wnd, WM_QUADRO, false);
    som::glass_hide(&painel().g);
    ui::gpu_limpa(&mut painel().g.s);
    backdrop::fade(painel().g.back, 0.0, 1.0, 0.0, 0.0);
    super::redesenhar();
}

unsafe fn desenhar(p: &Painel, dc: &ID2D1DeviceContext, fade: f32) {
    let (w, h) = p.grade.dimensoes();
    let r = som::menu_r();
    let pal = som::colors();
    let dark = ui::dark();
    let Ok(br) = dc.CreateSolidColorBrush(&pal.hover, None) else { return };
    let Ok(rt) = dc.cast::<ID2D1RenderTarget>() else { return };
    som::layer(dc, fade, None);
    let fundo = rf(0.0, 0.0, w, h);
    if !p.g.glass {
        br.SetColor(&if dark { col(0.17, 0.17, 0.18, 0.91) } else { col(0.965, 0.965, 0.965, 0.88) });
        dc.FillRoundedRectangle(&rr(fundo, r, r), &br);
    }
    if liquid::on() {
        liquid::rim0(&rt, fundo, r, dark);
    } else {
        br.SetColor(&if dark { col(0.0, 0.0, 0.0, 0.45) } else { col(0.0, 0.0, 0.0, 0.12) });
        dc.DrawRoundedRectangle(&rr(rf(0.5, 0.5, w - 0.5, h - 0.5), r, r), &br, 1.0, None);
        br.SetColor(&if dark { col(1.0, 1.0, 1.0, 0.14) } else { col(1.0, 1.0, 1.0, 0.50) });
        dc.DrawRoundedRectangle(&rr(rf(1.5, 1.5, w - 1.5, h - 1.5), r - 1.0, r - 1.0), &br, 1.0, None);
    }
    for i in p.grade.visiveis() {
        let img = &p.itens[i].img;
        let (x, y) = p.grade.centro(i);
        let ativo = p.destaque == Some(i);
        let baixo = ativo && p.pressionado.is_some_and(|(n, _)| n == i);
        if ativo {
            let a = CEL * 0.5 - 2.0;
            br.SetColor(&pal.hover);
            dc.FillRoundedRectangle(&rr(rf(x - a, y - a, x + a, y + a), 8.0, 8.0), &br);
        }
        if let Some(bmp) = ui::bitmap(&rt, img.w, img.h, &img.px) {
            let k = p.escala;
            let (l, t) = ((x * k - img.w as f32 / 2.0).round(), (y * k - img.h as f32 / 2.0).round());
            let dest = rf(l / k, t / k, (l + img.w as f32) / k, (t + img.h as f32) / k);
            rt.DrawBitmap(&bmp, Some(&dest), if baixo { 0.60 } else { 1.0 }, D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None);
        }
    }
    if p.grade.max_topo() > 0 {
        let passo = (h - 2.0 * M) / (p.grade.linhas + p.grade.max_topo()) as f32;
        let y = M + p.grade.topo as f32 * passo;
        br.SetColor(&pal.text2);
        dc.FillRoundedRectangle(&rr(rf(w - 6.0, y, w - 3.0, y + p.grade.linhas as f32 * passo), 1.5, 1.5), &br);
    }
    dc.PopLayer();
}

fn pintar() -> bool {
    let p = painel();
    if !p.aberto { return false; }
    let (w, h) = p.grade.dimensoes();
    let k = p.escala;
    let (wp, hp) = ((w * k).round() as i32, (h * k).round() as i32);
    let mo = anim::painel_barra(anim::now() - p.inicio);
    let Some(dc) = ui::gpu_begin(&mut p.g.s, wp, hp, k) else { return false };
    unsafe { desenhar(p, &dc, mo.fade) };
    ui::gpu_end(&mut p.g.s);
    let (cx, cy) = (wp as f32 * 0.5, if p.acima { hp as f32 } else { 0.0 });
    ui::gpu_scale(&p.g.s, mo.scale, cx, cy);
    som::glass_shape(&p.g, wp, hp, som::menu_r() * k, som::colors().tint, mo.fade, mo.scale, cx, cy);
    true
}

fn apontar(i: Option<usize>) {
    let p = painel();
    if p.destaque != i {
        p.destaque = i;
        dica::quer(p.g.wnd, i.map_or("", |n| &p.itens[n].nome), ui::dark());
        pintar();
    }
}

fn alvo_icone(i: usize, mouse: Option<POINT>) -> Option<tray::Alvo> {
    let p = painel();
    if !p.aberto || !p.grade.visiveis().contains(&i) { return None; }
    let mut origem = POINT::default();
    if !unsafe { ClientToScreen(p.g.wnd, &mut origem) }.as_bool() { return None; }
    Some(tray::Alvo::novo(origem, p.escala, p.grade.centro(i), ICONE, mouse))
}

pub(super) fn retangulo(chave: Chave) -> Option<RECT> {
    let i = painel().itens.iter().position(|c| c.chave == chave)?;
    Some(alvo_icone(i, None)?.rect)
}

pub(crate) fn menu_abriu(pid: u32, h: HWND, thread: u32) {
    if painel().menu.as_mut().is_some_and(|m| m.abrir(pid, h, thread)) {
        log!("bandeja: menu raiz, grade visível={}", unsafe { IsWindowVisible(painel().g.wnd) }.as_bool());
    }
}

pub(crate) fn menu_terminou(janela: Option<HWND>, thread: u32) {
    if painel().menu.is_some_and(|m| m.terminou(janela, thread)) {
        fechar();
    }
}

fn aguardar_menu(h: HWND) -> bool {
    unsafe {
        let mut pid = 0;
        if GetWindowThreadProcessId(h, Some(&mut pid)) == 0 || pid == 0 { return false; }
        if SetTimer(painel().g.wnd, T_MENU, 125, None) == 0 { return false; }
        painel().menu = Some(MenuApp::novo(pid, GetTickCount()));
    }
    dica::esconde();
    true
}

// Sem a troca de menus do Windows, consultar só a fila do app da frente.
// O temporizador também cobre o app que não abre menu ou morre enquanto está aberto.
fn conferir_menu() {
    let Some(m) = painel().menu else { return };
    unsafe {
        let mut pid = 0;
        if let Some((raiz, _)) = m.raiz {
            GetWindowThreadProcessId(raiz, Some(&mut pid));
            if pid != m.pid || !IsWindowVisible(raiz).as_bool() { fechar(); }
            return;
        }
        let fg = GetForegroundWindow();
        let thread = GetWindowThreadProcessId(fg, Some(&mut pid));
        let mut info = GUITHREADINFO { cbSize: std::mem::size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        let ativo = pid == m.pid && thread != 0 && (
            (GetGUIThreadInfo(thread, &mut info).is_ok() && info.flags.0 & (GUI_INMENUMODE.0 | GUI_POPUPMENUMODE.0) != 0)
            || (GetWindowLongW(fg, GWL_STYLE) as u32 & WS_POPUP.0 != 0 && GetWindowLongW(fg, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0)
        );
        if painel().menu.as_mut().is_some_and(|m| !m.aguardar(GetTickCount(), ativo)) {
            fechar();
        }
    }
}

fn acionar(i: usize, direito: bool, mouse: Option<POINT>) {
    let Some(c) = painel().itens.get(i) else { return };
    let chave = c.chave;
    let Some(alvo) = alvo_icone(i, mouse) else { return };
    let menu = direito || unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
    if !menu { fechar(); }
    let Some(atual) = chave.indice(&tray::icons()) else { fechar(); return };
    if menu && !aguardar_menu(chave.0) { fechar(); }
    tray::click(atual, if menu { WM_RBUTTONUP } else { WM_LBUTTONUP }, alvo);
}

unsafe extern "system" fn proc_(h: HWND, m: u32, wp: WPARAM, l: LPARAM) -> LRESULT {
    let alvo = || {
        let p = painel();
        p.grade.alvo(get_x_lparam(l) as f32 / p.escala, get_y_lparam(l) as f32 / p.escala)
    };
    match m {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            BeginPaint(h, &mut ps);
            let _ = EndPaint(h, &ps);
            pintar();
        }
        WM_QUADRO => {
            ui::frame_ack(h, WM_QUADRO);
            pintar();
            if !painel().aberto || anim::painel_barra(anim::now() - painel().inicio).done {
                ui::frame_clock(h, WM_QUADRO, false);
            }
        }
        WM_CLOSE | WM_DISPLAYCHANGE => fechar(),
        WM_CANCELMODE => { if painel().menu.is_none() { fechar(); } }
        WM_ACTIVATE if loword(wp.0) == WA_INACTIVE => {
            if painel().menu.is_none() && !win_painel::segurando() { fechar(); }
        }
        WM_TIMER if wp.0 == T_MENU => conferir_menu(),
        WM_TIMER => { let _ = win_painel::timer(h, wp.0); }
        _ if !painel().aberto => return DefWindowProcW(h, m, wp, l),
        WM_MOUSEACTIVATE if painel().menu.is_some() => return LRESULT(MA_NOACTIVATEANDEAT as isize),
        WM_KEYDOWN if painel().menu.is_some() && wp.0 == VK_ESCAPE.0 as usize => fechar(),
        WM_MOUSEMOVE | WM_MOUSELEAVE | WM_MOUSEWHEEL | WM_LBUTTONDOWN | WM_LBUTTONUP |
        WM_RBUTTONDOWN | WM_RBUTTONUP | WM_KEYDOWN | WM_SYSKEYDOWN if painel().menu.is_some() => {}
        WM_MOUSEMOVE => {
            let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            let _ = TrackMouseEvent(&mut t);
            apontar(alvo());
        }
        WM_MOUSELEAVE => {
            painel().pressionado = None;
            apontar(None);
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
            dica::esconde();
            let i = alvo();
            painel().destaque = i;
            painel().pressionado = i.map(|n| (n, m == WM_RBUTTONDOWN));
            pintar();
        }
        WM_LBUTTONUP | WM_RBUTTONUP => {
            let pressionado = painel().pressionado.take();
            if let Some((i, dir)) = pressionado.filter(|&(n, d)| Some(n) == alvo() && d == (m == WM_RBUTTONUP)) {
                acionar(i, dir, Some(POINT { x: get_x_lparam(l), y: get_y_lparam(l) }));
            } else {
                pintar();
            }
        }
        WM_MOUSEWHEEL => {
            let p = painel();
            p.roda += (wp.0 >> 16) as i16 as i32;
            let passos = p.roda / 120;
            p.roda %= 120;
            let topo = (p.grade.topo as i32 - passos).clamp(0, p.grade.max_topo() as i32) as usize;
            if topo != p.grade.topo {
                p.grade.topo = topo;
                p.pressionado = None;
                p.destaque = None;
                dica::esconde();
                pintar();
            }
        }
        WM_SYSKEYDOWN if win_painel::tecla(h, wp.0 as u16, fechar) => {}
        WM_KEYDOWN => {
            let vk = VIRTUAL_KEY(wp.0 as u16);
            if win_painel::tecla(h, vk.0, fechar) { return LRESULT(0); }
            match vk {
                VK_ESCAPE => fechar(),
                VK_RETURN | VK_SPACE | VK_APPS => {
                    if let Some(i) = painel().destaque { acionar(i, vk == VK_APPS, None); }
                }
                VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_HOME | VK_END => {
                    let p = painel();
                    let i = p.grade.mover(p.destaque, vk);
                    apontar(i);
                }
                _ => return DefWindowProcW(h, m, wp, l),
            }
        }
        _ => return DefWindowProcW(h, m, wp, l),
    }
    LRESULT(0)
}

fn posicao(tela: RECT, item: RECT, w: i32, h: i32, margem: i32, acima: bool) -> (i32, i32) {
    let x = item.left + (item.right - item.left - w) / 2;
    let y = if acima { item.top - h - margem } else { item.bottom + margem };
    (x.min(tela.right - w - margem).max(tela.left + margem), y.min(tela.bottom - h).max(tela.top))
}

pub(super) fn alternar(barra: HWND, item: RECT, icons: &[TrayIcon], visiveis: &[i32]) -> bool {
    if painel().aberto {
        fechar();
        return true;
    }
    if painel().fechado.is_some_and(|t| unsafe { GetTickCount() }.wrapping_sub(t) < 250) {
        return true;
    }
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    let hm = unsafe { MonitorFromWindow(barra, MONITOR_DEFAULTTONEAREST) };
    if !unsafe { GetMonitorInfoW(hm, &mut mi) }.as_bool() { return false; }
    let k = ui::scale_mon(hm);
    let lado = (ICONE * k).round() as u32;
    let dark = ui::dark() && !liquid::leopard();
    let itens: Vec<_> = icons.iter().enumerate()
        .filter(|(i, t)| !visiveis.contains(&(*i as i32)) && disponivel(t))
        .map(|(_, t)| Celula {
            chave: Chave::de(t), nome: nome(t),
            img: ui::Img { w: lado, h: lado, px: crate::barraicones::resolve(t, lado, dark, true) },
        }).collect();
    if itens.is_empty() { return false; }
    if painel().g.wnd.0.is_null() {
        let Ok(modulo) = (unsafe { GetModuleHandleW(None) }) else { return false };
        let mut g = som::Glass::default();
        if !unsafe { som::make_glass(&mut g, HINSTANCE(modulo.0), w!("ShellBandejaPainel"), Some(proc_), false, w!("")) } {
            unsafe {
                if !g.wnd.0.is_null() { let _ = DestroyWindow(g.wnd); }
                if !g.back.0.is_null() { let _ = DestroyWindow(g.back); }
            }
            return false;
        }
        painel().g = g;
    }
    let tela = mi.rcMonitor;
    let acima = barra == super::s().bar && super::embaixo();
    let altura = if acima { item.top - tela.top } else { tela.bottom - item.bottom };
    let grade = Grade::nova(itens.len(), (tela.right - tela.left) as f32 / k - 10.0, altura as f32 / k - 10.0);
    let (w, h) = grade.dimensoes();
    let (wp, hp) = ((w * k).round() as i32, (h * k).round() as i32);
    let (x, y) = posicao(tela, item, wp, hp, (4.0 * k).round() as i32, acima);
    let (wnd, back) = (painel().g.wnd, painel().g.back);
    unsafe {
        let _ = SetWindowPos(back, HWND_TOPMOST, x, y, wp, hp, SWP_NOACTIVATE);
        let _ = SetWindowPos(wnd, HWND_TOPMOST, x, y, wp, hp, SWP_NOACTIVATE);
    }
    let p = painel();
    p.barra = barra;
    p.grade = grade;
    p.escala = k;
    p.acima = acima;
    p.itens = itens;
    p.roda = 0;
    p.aberto = true;
    p.inicio = anim::now();
    if !pintar() {
        fechar();
        return false;
    }
    som::glass_place(&painel().g, x, y, wp, hp, true);
    unsafe {
        let _ = SetForegroundWindow(wnd);
        let _ = SetFocus(wnd);
    }
    ui::frame_clock(wnd, WM_QUADRO, true);
    super::redesenhar();
    true
}

// --foto --painel=bandeja usa apenas imagens do pacote, sem consultar os apps em execução.
pub(super) fn exemplo() -> bool {
    painel().aberto && painel().g.wnd.0.is_null()
}

pub(super) fn preparar_foto() {
    let k = ui::foto_scale();
    let mut itens = Vec::new();
    for nome in ["Discord", "Spotify", "WhatsApp", "Dropbox", "Steam", "Firefox", "Slack", "Zoom", "Brave", "Chrome", "vscode", "AnyDesk"] {
        if let Some(img) = ui::load_png(&ui::pack_icon(nome)) {
            itens.push(Celula { chave: Chave::default(), nome: nome.to_string(), img: ui::reduz(img, (ICONE * k).round() as u32) });
        }
    }
    let p = painel();
    p.grade = Grade::nova(itens.len(), 300.0, 360.0);
    p.itens = itens;
    p.escala = k;
    p.aberto = !p.itens.is_empty();
    p.inicio = anim::now() - 10_000.0;
    p.destaque = Some(2);
}

pub(super) fn foto(tela: f32, centro: f32) {
    let p = painel();
    let w = p.grade.dimensoes().0;
    let x = (centro - w / 2.0).min(tela - w - 4.0).max(4.0);
    p.g.s.foto_pos = ((x * p.escala).round(), ((super::bar_pt() + 4.0) * p.escala).round());
    pintar();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_aguarda_o_app_certo_e_o_fim_da_raiz() {
        let mut m = MenuApp::novo(123, 10);
        let raiz = HWND(1usize as _);
        let sub = HWND(2usize as _);
        assert!(!m.abrir(456, sub, 1));
        assert!(!m.terminou(Some(raiz), 1));
        assert!(m.abrir(123, raiz, 1));
        assert!(!m.abrir(123, sub, 1));
        assert!(!m.terminou(Some(sub), 1));
        assert!(!m.terminou(None, 2));
        assert!(m.terminou(Some(raiz), 1));
        assert!(m.terminou(None, 1));
    }

    #[test]
    fn menu_sem_resposta_libera_a_grade() {
        let mut m = MenuApp::novo(123, u32::MAX - 99);
        assert!(m.aguardar(899, false));
        assert!(!m.aguardar(900, false));
    }

    #[test]
    fn menu_externo_mantem_a_grade_ate_fechar() {
        let mut m = MenuApp::novo(123, 30);
        assert!(m.aguardar(100, false));
        assert!(m.aguardar(300, true));
        assert!(m.aguardar(60000, true));
        assert!(!m.aguardar(60125, false));
        let mut curto = MenuApp::novo(123, 20);
        assert!(curto.aguardar(150, true));
        assert!(!curto.aguardar(275, false));
    }

    #[test]
    fn grade_compacta_sem_celulas_fantasmas() {
        for (n, colunas, linhas) in [(1, 1, 1), (6, 3, 2), (9, 3, 3), (12, 4, 3), (16, 4, 4), (23, 5, 5)] {
            let g = Grade::nova(n, 1024.0, 768.0);
            assert_eq!((g.colunas, g.linhas), (colunas, linhas));
            assert_eq!(g.alvo(1.0, 2.0), None);
            let (w, h) = g.dimensoes();
            assert_eq!(g.alvo(w - M, M), None);
            assert_eq!(g.alvo(M, h - M), None);
            for i in 0..colunas * linhas {
                let (x, y) = g.centro(i);
                assert_eq!(g.alvo(x, y), (i < n).then_some(i));
            }
        }
    }

    #[test]
    fn grade_rolagem_e_teclado_alcancam_o_ultimo_icone() {
        for n in 1..=129 {
            let mut g = Grade::nova(n, 180.0, 150.0);
            let (w, h) = g.dimensoes();
            assert!(w <= 180.0 && h <= 150.0);
            let mut atual = None;
            for i in 0..n {
                atual = g.mover(atual, VK_RIGHT);
                assert_eq!(atual, Some(i));
                assert!(g.visiveis().contains(&i));
                let (x, y) = g.centro(i);
                assert_eq!(g.alvo(x, y), Some(i));
            }
            assert_eq!(g.topo, g.max_topo());
            assert_eq!(g.mover(atual, VK_HOME), Some(0));
            assert_eq!(g.topo, 0);
            assert_eq!(g.mover(None, VK_END), Some(n - 1));
        }
    }

    #[test]
    fn posicao_no_monitor_da_seta_com_barra_em_cima_ou_embaixo() {
        let tela = RECT { left: -1920, top: -100, right: 0, bottom: 980 };
        for escala in [1.0_f32, 1.25, 1.5, 2.0] {
            let (w, h, m) = ((176.0 * escala) as i32, (136.0 * escala) as i32, (4.0 * escala) as i32);
            for acima in [true, false] {
                for left in [-1920, -960, -30] {
                    let top = if acima { 920 } else { -100 };
                    let r = RECT { left, top, right: left + 30, bottom: top + 60 };
                    let (x, y) = posicao(tela, r, w, h, m, acima);
                    assert!(x >= tela.left + m && x + w <= tela.right - m);
                    assert_eq!(y, if acima { r.top - m - h } else { r.bottom + m });
                }
            }
        }
    }

    #[test]
    fn clique_nao_muda_de_app_quando_a_bandeja_muda() {
        let ico = |uid, guid| TrayIcon { uid, guid: GUID::from_u128(guid), icon: HICON(1usize as _), ..Default::default() };
        let mut v = vec![ico(0, 1), ico(0, 2), ico(3, 0)];
        let k = Chave::de(&v[1]);
        v.remove(0);
        assert_eq!(k.indice(&v), Some(0));
        v[0].hidden = true;
        assert_eq!(k.indice(&v), None);
        v.remove(0);
        assert_eq!(k.indice(&v), None);
        assert!(!disponivel(&TrayIcon::default()));
        assert!(!disponivel(&ico(0, 0x7820ae82_0000_0000_0000_000000000000)));
    }
}
