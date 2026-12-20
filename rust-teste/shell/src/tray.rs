//! tray.cpp: bandeja própria. Uma Shell_TrayWnd acima da do Explorador recebe o Shell_NotifyIcon dos apps (WM_COPYDATA)
//! e repassa tudo ao Explorador. O modo nativo (pela MacBarra) não foi portado.
#![allow(dead_code)]

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};

use comum::windows::core::*;
use comum::windows::Win32::Foundation::*;
use comum::windows::Win32::Graphics::Gdi::{DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS};
use comum::windows::Win32::System::DataExchange::COPYDATASTRUCT;
use comum::windows::Win32::System::SystemInformation::GetTickCount;
use comum::windows::Win32::System::Threading::*;
use comum::windows::Win32::UI::Input::KeyboardAndMouse::{keybd_event, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP};
use comum::windows::Win32::UI::Shell::*;
use comum::windows::Win32::UI::WindowsAndMessaging::*;
use comum::*;

use crate::{log, shell};

#[derive(Clone, Default)]
pub struct TrayIcon {
    pub hwnd: HWND,
    pub uid: u32,
    pub guid: GUID,
    pub callback: u32,
    pub version: u32,
    pub icon: HICON,
    pub tip: String,
    pub hidden: bool,
    /// issue #502: quantas vezes o escondido trocou desde trocas_desde (piscar)
    pub trocas: u8,
    pub trocas_desde: u32,
    pub(crate) ancora: Option<(RECT, u32)>,
}
/// os pixels do ícone (cor e máscara) num número: o mesmo desenho dá o mesmo número, com qualquer handle
fn icone_hash(h: HICON) -> u64 {
    unsafe {
        let mut ii = ICONINFO::default();
        if GetIconInfo(h, &mut ii).is_err() {
            return h.0 as u64;
        }
        let mut hs = 0xcbf2_9ce4_8422_2325u64;
        for b in [ii.hbmColor, ii.hbmMask] {
            if b.0.is_null() {
                continue;
            }
            let mut bm = BITMAP::default();
            GetObjectW(b, std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut c_void));
            let (w, hh) = (bm.bmWidth, bm.bmHeight.abs());
            if w > 0 && hh > 0 && w <= 256 && hh <= 512 {
                let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -hh, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() }, ..Default::default() };
                let mut v = vec![0u8; (w * hh * 4) as usize];
                let dc = GetDC(None);
                let ok = GetDIBits(dc, b, 0, hh as u32, Some(v.as_mut_ptr() as *mut c_void), &bi as *const _ as *mut _, DIB_RGB_COLORS) > 0;
                ReleaseDC(None, dc);
                hs ^= (w as u64) << 32 | hh as u64;
                hs = hs.wrapping_mul(0x100_0000_01b3);
                if ok {
                    for x in v.chunks_exact(8) {
                        hs ^= u64::from_le_bytes([x[0], x[1], x[2], x[3], x[4], x[5], x[6], x[7]]);
                        hs = hs.wrapping_mul(0x100_0000_01b3);
                    }
                }
            }
            let _ = DeleteObject(b);
        }
        hs
    }
}
/// ícone todo transparente (o "apagado" de quem pisca o ícone da bandeja)
fn icone_vazio(h: HICON) -> bool {
    unsafe {
        let mut ii = ICONINFO::default();
        if GetIconInfo(h, &mut ii).is_err() {
            return false;
        }
        let mut vazio = false;
        if !ii.hbmColor.0.is_null() {
            let mut bm = BITMAP::default();
            GetObjectW(ii.hbmColor, std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut c_void));
            let (w, hh) = (bm.bmWidth, bm.bmHeight.abs());
            if bm.bmBitsPixel == 32 && w > 0 && hh > 0 && w <= 256 && hh <= 256 {
                let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -hh, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() }, ..Default::default() };
                let mut v = vec![0u8; (w * hh * 4) as usize];
                let dc = GetDC(None);
                let ok = GetDIBits(dc, ii.hbmColor, 0, hh as u32, Some(v.as_mut_ptr() as *mut c_void), &bi as *const _ as *mut _, DIB_RGB_COLORS) > 0;
                ReleaseDC(None, dc);
                vazio = ok && v.chunks_exact(4).all(|p| p[3] == 0 && p[0] == 0 && p[1] == 0 && p[2] == 0);
            }
            let _ = DeleteObject(ii.hbmColor);
        }
        if !ii.hbmMask.0.is_null() {
            let _ = DeleteObject(ii.hbmMask);
        }
        vazio
    }
}

#[repr(C, packed(4))]
#[derive(Clone, Copy)]
struct NotifyIconData32 {
    cb_size: u32,
    hwnd: u32,
    uid: u32,
    flags: u32,
    callback: u32,
    icon: u32,
    tip: [u16; 128],
    state: u32,
    state_mask: u32,
    info: [u16; 256],
    version: u32,
    info_title: [u16; 64],
    info_flags: u32,
    guid: GUID,
    balloon: u32,
}
const OFS_TIP: usize = 24;

struct St {
    icons: Vec<TrayIcon>,
    tray: HWND,
    changed: Option<Box<dyn Fn()>>,
    aviso_pendente: bool,
    aviso_desde: u32,
}
static ST: Global<Option<St>> = Global::new(None);
fn s() -> &'static mut St {
    ST.get().get_or_insert_with(|| St { icons: Vec::new(), tray: HWND::default(), changed: None, aviso_pendente: false, aviso_desde: 0 })
}
pub fn icons() -> Vec<TrayIcon> {
    s().icons.clone()
}
/// modo foto: ícones de exemplo (os dados ficam só na memória)
pub fn set_icons(v: Vec<TrayIcon>) {
    s().icons = v;
}
fn explorer_tray() -> HWND {
    unsafe {
        let mut h = HWND::default();
        loop {
            h = FindWindowExW(None, h, w!("Shell_TrayWnd"), PCWSTR::null()).unwrap_or_default();
            if h.0.is_null() {
                return h;
            }
            if h != s().tray {
                return h;
            }
        }
    }
}
/// O ITaskbarList3 (progresso e miniaturas na barra de tarefas) procura a primeira Shell_TrayWnd e lê dela a propriedade
/// "TaskbandHWND" (a lista de botões do Explorador). A nossa fica na frente e não tinha: o HrInit devolvia E_NOTIMPL, e
/// programas que não conferem isso caíam (o NanaZip 7.0.1882 ao extrair: M2Team/NanaZip#1065). Copiamos a do
/// Explorador (escondido): as chamadas vão para a barra dele, como no Windows com a barra escondida. A cada keepalive,
/// porque o Explorador pode reiniciar com outra.
fn copia_taskband() {
    let t = s().tray;
    if t.0.is_null() {
        return;
    }
    unsafe {
        let ex = explorer_tray();
        let dele = if ex.0.is_null() { HANDLE::default() } else { GetPropW(ex, w!("TaskbandHWND")) };
        if GetPropW(t, w!("TaskbandHWND")) == dele {
            return;
        }
        if dele.0.is_null() {
            let _ = RemovePropW(t, w!("TaskbandHWND"));
        } else {
            let _ = SetPropW(t, w!("TaskbandHWND"), dele);
        }
        log!("bandeja: TaskbandHWND do Explorador {:?}", dele.0);
    }
}
fn find(n: &NotifyIconData32) -> Option<usize> {
    let (flags, guid, hwnd, uid) = (n.flags, n.guid, n.hwnd, n.uid);
    // PR #461 (Enesuygurs): com NIF_GUID o Windows identifica o ícone só pelo GUID. Dois ícones de GUIDs diferentes na
    // mesma janela e com o mesmo uid (quase sempre 0) se confundiam e um apagava o outro
    if flags & NIF_GUID.0 != 0 && guid != GUID::zeroed() {
        return s().icons.iter().position(|c| c.guid == guid);
    }
    s().icons.iter().position(|c| c.hwnd.0 as usize == hwnd as usize && c.uid == uid)
}
pub fn is_privacy(t: &TrayIcon) -> bool {
    t.guid.data1 == 0x7820AE82
}
/// pelo texto do ícone (em qualquer idioma do Windows que conhecemos): 1 microfone, 2 câmera
pub fn privacy_bits() -> i32 {
    let mut bits = 0;
    for t in &s().icons {
        if !is_privacy(t) || t.hidden {
            continue;
        }
        let s_ = t.tip.to_lowercase();
        let cam = ["camera", "câmera", "cámara", "caméra", "kamera", "fotocamera", "камер", "カメラ", "카메라", "摄像", "相机", "webcam"].iter().any(|w_| s_.contains(w_));
        let mut mic = ["micro", "mikro", "микрофон", "マイク", "마이크", "麦克风"].iter().any(|w_| s_.contains(w_));
        if !cam && !mic {
            mic = true;
        }
        bits |= mic as i32 | (cam as i32) << 1;
    }
    bits
}
/// o ícone de privacidade do Windows diz que o microfone está com o WacOS ("WacOSShell is using your microphone"), sem
/// outro app (com 2 ou mais apps o texto não diz quais, e aí conta). Para ilha::priv_efetivo (privacidade_sem_wacos)
pub fn privacy_so_wacos() -> bool {
    s().icons.iter().any(|t| is_privacy(t) && !t.hidden && t.tip.to_lowercase().contains("wacos"))
}
fn apply(c: &mut TrayIcon, n: &NotifyIconData32) {
    let fl = n.flags;
    unsafe {
        if fl & NIF_MESSAGE.0 != 0 {
            c.callback = n.callback;
        }
        if fl & NIF_ICON.0 != 0 {
            // issue #502: o WeChat e o DingTalk "piscam" o ícone com mensagem nova trocando entre o ícone e um vazio
            // (nulo ou todo transparente) a cada meio segundo; na barra do Mac o ícone sumia e voltava e os outros
            // andavam junto. O vazio não substitui o ícone que já está lá (no Mac o ícone fica parado)
            let hi = n.icon;
            let novo = if hi != 0 { CopyIcon(HICON(hi as usize as *mut c_void)).unwrap_or_default() } else { HICON::default() };
            if !c.icon.0.is_null() && (novo.0.is_null() || icone_vazio(novo)) {
                if !novo.0.is_null() {
                    let _ = DestroyIcon(novo);
                }
            } else if !c.icon.0.is_null() && !novo.0.is_null() && icone_hash(novo) == icone_hash(c.icon) {
                // o mesmo desenho de novo (o app manda NIM_MODIFY com o ícone a cada segundo só para mudar a dica): fica
                // com a cópia que já temos. A cópia nova tinha outro handle e a barra de menus inteira era redesenhada
                // na thread da interface a cada segundo (~40 ms, 18/12)
                let _ = DestroyIcon(novo);
            } else {
                if !c.icon.0.is_null() {
                    let _ = DestroyIcon(c.icon);
                }
                c.icon = novo;
            }
        }
        if fl & NIF_TIP.0 != 0 {
            let tip = n.tip;
            c.tip = from_w(&tip);
        }
        let (st, sm) = (n.state, n.state_mask);
        if fl & NIF_STATE.0 != 0 && sm & NIS_HIDDEN.0 != 0 {
            let esconde = st & NIS_HIDDEN.0 != 0;
            // o mesmo pisca pelo estado escondido: mostra/esconde 3 vezes em 4 s = piscando, fica à mostra
            if esconde != c.hidden {
                let agora = GetTickCount();
                if agora.wrapping_sub(c.trocas_desde) > 4000 {
                    c.trocas_desde = agora;
                    c.trocas = 0;
                }
                c.trocas = c.trocas.saturating_add(1);
            }
            c.hidden = esconde && !(c.trocas >= 3 && GetTickCount().wrapping_sub(c.trocas_desde) <= 4000);
        }
        if fl & NIF_GUID.0 != 0 {
            c.guid = n.guid;
        }
    }
}
// Só a entrada da bandeja é dona da cópia criada em apply. Os clones de TrayIcon
// usados no desenho e no clique apenas consultam o mesmo HICON.
fn remover_icone(icons: &mut Vec<TrayIcon>, i: usize) {
    let c = icons.remove(i);
    if !c.icon.is_invalid() {
        unsafe { let _ = DestroyIcon(c.icon); }
    }
}

#[test]
fn remover_icone_libera_apenas_a_copia_da_bandeja() {
    unsafe {
        let original = LoadIconW(None, IDI_APPLICATION).unwrap();
        let copia = CopyIcon(original).unwrap();
        let mut icons = vec![TrayIcon { icon: copia, ..Default::default() }, TrayIcon::default()];
        remover_icone(&mut icons, 0);
        assert!(CopyIcon(copia).is_err());
        let outra = CopyIcon(original).unwrap();
        DestroyIcon(outra).unwrap();
        remover_icone(&mut icons, 0);
        assert!(icons.is_empty());
    }
}

fn on_notify(msg: u32, n: &NotifyIconData32) -> bool {
    let i = find(n);
    let m = NOTIFY_ICON_MESSAGE(msg);
    // PR #461 (Enesuygurs): MODIFY de um ícone que não temos entra como ADD. Antes voltava FALSE, mas a barra do Windows
    // (escondida) conhece o ícone e responde TRUE, então o app nunca mandava o ADD de novo e o ícone não aparecia: os
    // que já estavam na barra do Windows antes do Shell e não respondem ao TaskbarCreated
    let modify_novo = m == NIM_MODIFY && i.is_none() && n.flags & NIF_ICON.0 != 0 && n.icon != 0 && unsafe { IsWindow(HWND(n.hwnd as usize as *mut c_void)).as_bool() };
    match m {
        NIM_ADD | NIM_MODIFY if m == NIM_ADD || modify_novo => {
            if let Some(i) = i {
                // o mesmo GUID de novo (o app reabriu): fica com a janela e o uid novos, senão o clique ia à janela morta
                let c = &mut s().icons[i];
                c.hwnd = HWND(n.hwnd as usize as *mut c_void);
                c.uid = n.uid;
                c.ancora = None;
                c.version = 0;
                apply(c, n);
            } else {
                let mut c = TrayIcon { hwnd: HWND(n.hwnd as usize as *mut c_void), uid: n.uid, ..Default::default() };
                apply(&mut c, n);
                log!("bandeja: + {} uid {} guid {:08X} tip \"{}\"{}", shell::class_name(c.hwnd), c.uid, c.guid.data1, c.tip, if modify_novo { " (pelo MODIFY)" } else { "" });
                s().icons.push(c);
            }
        }
        NIM_MODIFY => match i {
            Some(i) => apply(&mut s().icons[i], n),
            None => return false,
        },
        NIM_DELETE => match i {
            Some(i) => {
                remover_icone(&mut s().icons, i);
            }
            None => return false,
        },
        NIM_SETVERSION => match i {
            Some(i) => s().icons[i].version = n.version,
            None => return false,
        },
        NIM_SETFOCUS => {}
        _ => return false,
    }
    mudanca_adiada();
    crate::ilha::privacidade_mudou();
    true
}
/// a barra redesenha uma vez a cada 40 ms no máximo: um ícone que pisca ou um app que manda vários NIM_MODIFY seguidos
/// redesenhava a barra inteira a cada mensagem, na mesma thread que trata os cliques
fn mudanca_adiada() {
    unsafe extern "system" fn agora(h: HWND, _: u32, id: usize, _: u32) {
        let _ = KillTimer(h, id);
        if let Some(f) = &s().changed {
            f();
        }
    }
    let t = s().tray;
    if t.0.is_null() {
        if let Some(f) = &s().changed {
            f();
        }
        return;
    }
    unsafe {
        SetTimer(t, 0x7A1, 40, Some(agora));
    }
}
/// repassa à barra do Windows (escondida), com limite de tempo: um Explorador travado não segura o Shell
fn forward(m: u32, w_: WPARAM, l: LPARAM) -> LRESULT {
    let ex = explorer_tray();
    if ex.0.is_null() {
        return LRESULT(0);
    }
    let mut r = 0usize;
    unsafe {
        if SendMessageTimeoutW(ex, m, w_, l, SMTO_ABORTIFHUNG | SMTO_NORMAL, 300, Some(&mut r)).0 != 0 {
            LRESULT(r as isize)
        } else {
            LRESULT(0)
        }
    }
}
/// issue #384: barras de outros programas que reservam uma borda da tela (AppBar: SideDesk). O SHAppBarMessage chega
/// como WM_COPYDATA com dwData 0 (APPBARMSGDATA3264: hWnd em 32 bits no byte 4, uEdge no 12, ABM_* no 40); o
/// Explorador continua tratando, o Shell só anota quem reserva qual borda (principal::work_area_for desconta)
/// (hwnd, borda, faixa pedida no ABM_SETPOS / APPBARDATA.rc)
/// issue #319: a janela de um appbar (MyDockFinder) pode ser bem maior que a faixa que ele realmente reserva —
/// espaço transparente para ampliação/sombra. O Windows usa o rc pedido, não o GetWindowRect inteiro.
static APPBARS: Global<Vec<(isize, u32, RECT)>> = Global::new(Vec::new());
unsafe fn anota_appbar(cd: &COPYDATASTRUCT) {
    if cd.lpData.is_null() || cd.cbData < 44 {
        return;
    }
    let b = cd.lpData as *const u8;
    let hw = HWND(*(b.add(4) as *const u32) as usize as *mut c_void);
    let edge = *(b.add(12) as *const u32);
    let msg = *(b.add(40) as *const u32);
    if !IsWindow(hw).as_bool() || crate::apps::is_shell_window(hw) {
        return;
    }
    // APPBARDATA de 32 bits viajando em WM_COPYDATA (APPBARMSGDATA3264):
    // cbSize 0, hWnd 4, uCallbackMessage 8, uEdge 12, rc 16..32, lParam 32, uMsg 40.
    // rc é a faixa que o app pediu ao Windows reservar (ABM_SETPOS) — issue #319.
    let pedido = RECT {
        left: *(b.add(16) as *const i32),
        top: *(b.add(20) as *const i32),
        right: *(b.add(24) as *const i32),
        bottom: *(b.add(28) as *const i32),
    };
    let v = APPBARS.get();
    let pos = v.iter().position(|a| a.0 == hw.0 as isize);
    if msg == 1 {
        // ABM_REMOVE
        if let Some(i) = pos {
            v.remove(i);
            log!("appbar: saiu {:?}", hw.0);
            // O app pode estar apenas trocando de sessão/janela e já volta com um rc de animação.
            // Preserva a última área estável em vez de adotar o valor temporário.
            if shell::class_name(hw) != "MyDockAPP" {
                crate::principal::refresh_after_session_change();
            }
        }
    } else if msg == 3 && edge <= 3 {
        // ABM_SETPOS
        let atual = (hw.0 as isize, edge, pedido);
        match pos {
            Some(i) => {
                if v[i] != atual {
                    log!("appbar: {:?} muda a borda {} ({},{}-{},{})", hw.0, edge, pedido.left, pedido.top, pedido.right, pedido.bottom);
                }
                v[i] = atual;
            }
            None => {
                v.push(atual);
                log!("appbar: {:?} reserva a borda {} ({},{}-{},{})", hw.0, edge, pedido.left, pedido.top, pedido.right, pedido.bottom);
            }
        }
    } else {
        return;
    }
    unsafe extern "system" fn depois(h: HWND, _: u32, id: usize, _: u32) {
        let _ = KillTimer(h, id);
        crate::principal::apply_work_area();
    }
    // Deixa o encaminhamento ao Explorador terminar antes de ler a área negociada do MyDockFinder.
    let delay = if shell::class_name(hw) == "MyDockAPP" { 100 } else { 5000 };
    SetTimer(s().tray, 384, delay, Some(depois));
}
/// as barras que reservam uma borda (hwnd, borda: 0 esquerda, 1 topo, 2 direita, 3 embaixo)
pub fn app_bars() -> Vec<(HWND, u32, RECT)> {
    let v = APPBARS.get();
    v.retain(|a| unsafe { IsWindow(HWND(a.0 as *mut c_void)).as_bool() });
    v.iter().map(|a| (HWND(a.0 as *mut c_void), a.1, a.2)).collect()
}
/// O app pode consultar a posição pelo Shell_NotifyIconGetRect depois de a gaveta
/// fechar. Durante o callback vale a posição do próprio ícone na tela do clique.
pub struct Alvo {
    pub rect: RECT,
    ponto: POINT,
}

impl Alvo {
    pub fn novo(origem: POINT, escala: f32, centro: (f32, f32), lado: f32, mouse: Option<POINT>) -> Self {
        let px = |x: f32| (x * escala).round() as i32;
        let centro = POINT { x: px(centro.0), y: px(centro.1) };
        let lado = px(lado).max(1);
        let left = origem.x + centro.x - lado / 2;
        let top = origem.y + centro.y - lado / 2;
        let p = mouse.unwrap_or(centro);
        Self {
            rect: RECT { left, top, right: left + lado, bottom: top + lado },
            ponto: POINT { x: origem.x + p.x, y: origem.y + p.y },
        }
    }
}

fn solicitado(icons: &[TrayIcon], hwnd: u32, uid: u32, guid: GUID) -> Option<&TrayIcon> {
    if guid != GUID::zeroed() {
        return icons.iter().find(|c| c.guid == guid);
    }
    let mut candidatos = icons.iter().filter(|c| c.hwnd.0 as u32 == hwnd && c.uid == uid);
    let unico = candidatos.next()?;
    candidatos.next().is_none().then_some(unico)
}

fn recente(c: &TrayIcon, agora: u32) -> Option<RECT> {
    c.ancora.filter(|&(_, t)| agora.wrapping_sub(t) < 2000).map(|(r, _)| r)
}

fn resposta(pedido: u32, r: RECT) -> Option<LRESULT> {
    let (x, y) = match pedido {
        1 => (r.left, r.top),
        2 => (r.right - r.left, r.bottom - r.top),
        _ => return None,
    };
    Some(LRESULT(((x as u16 as u32) | ((y as u16 as u32) << 16)) as isize))
}

unsafe fn responde_retangulo(cd: &COPYDATASTRUCT) -> Option<LRESULT> {
    if cd.cbData < 24 || cd.lpData.is_null() {
        return None;
    }
    // WM_COPYDATA: magia, pedido, cbSize, reservado, hWnd de 32 bits, uID, guidItem.
    let d = cd.lpData as *const u32;
    if d.read_unaligned() != 0x3475_3423 {
        return None;
    }
    let guid = if cd.cbData >= 40 { d.add(6).cast::<GUID>().read_unaligned() } else { GUID::zeroed() };
    let c = solicitado(&s().icons, d.add(4).read_unaligned(), d.add(5).read_unaligned(), guid)?.clone();
    let r = recente(&c, GetTickCount()).or_else(|| crate::menubar::retangulo_bandeja(&c)).unwrap_or_else(|| {
        // Sem barra visível, ainda responder aos apps que exigem um retângulo.
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        Alvo::novo(p, 1.0, (0.0, 0.0), 22.0, None).rect
    });
    resposta(d.add(1).read_unaligned(), r)
}
unsafe extern "system" fn tray_proc(h: HWND, m: u32, w_: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_COPYDATA && l.0 != 0 {
        let cd = &*(l.0 as *const COPYDATASTRUCT);
        if cd.dwData == 3 {
            if let Some(r) = responde_retangulo(cd) {
                return r;
            }
        }
        if cd.dwData == 0 {
            anota_appbar(cd);
        }
        if cd.dwData == 1 && cd.cbData as usize >= 8 + OFS_TIP && !cd.lpData.is_null() {
            let mut n: NotifyIconData32 = std::mem::zeroed();
            let len = std::mem::size_of::<NotifyIconData32>().min(cd.cbData as usize - 8);
            let src = (cd.lpData as *const u8).add(8);
            let msg = *(cd.lpData as *const u32).add(1);
            std::ptr::copy_nonoverlapping(src, &mut n as *mut _ as *mut u8, len);
            let ours = on_notify(msg, &n);
            let theirs = forward(m, w_, l);
            return LRESULT((ours || theirs.0 != 0) as isize);
        }
        return forward(m, w_, l);
    }
    if m == WM_WINDOWPOSCHANGED && (*(l.0 as *const WINDOWPOS)).flags.0 & SWP_SHOWWINDOW.0 != 0 {
        let _ = ShowWindow(h, SW_HIDE);
    }
    // mensagens registradas (>= 0xC000) não são do protocolo da bandeja
    if (WM_USER..0xC000).contains(&m) || m == WM_COMMAND || m == WM_ACTIVATEAPP {
        return forward(m, w_, l);
    }
    DefWindowProcW(h, m, w_, l)
}
/// outra Shell_TrayWnd de um WacOSShell (o antigo, num reinício, ainda fechando)
fn outro_shell_com_bandeja() -> bool {
    unsafe {
        let mut h = HWND::default();
        loop {
            h = FindWindowExW(None, h, w!("Shell_TrayWnd"), PCWSTR::null()).unwrap_or_default();
            if h.0.is_null() {
                return false;
            }
            if h == s().tray {
                continue;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if pid == 0 || pid == GetCurrentProcessId() {
                continue;
            }
            if crate::apps::exe_of_pid(pid).to_lowercase().contains("wacosshell") {
                return true;
            }
        }
    }
}
fn avisar_apps() {
    s().aviso_pendente = false;
    unsafe {
        let _ = SendNotifyMessageW(HWND_BROADCAST, RegisterWindowMessageW(w!("TaskbarCreated")), WPARAM(0), LPARAM(0));
    }
}
pub fn start(changed: Box<dyn Fn()>) {
    s().changed = Some(changed);
    unsafe {
        let mut tc = WNDCLASSW { lpfnWndProc: Some(tray_proc), hInstance: shell::inst(), lpszClassName: w!("Shell_TrayWnd"), ..Default::default() };
        RegisterClassW(&tc);
        tc.lpszClassName = w!("TrayNotifyWnd");
        RegisterClassW(&tc);
        let mut tb = RECT { left: 0, top: 0, right: 1, bottom: 1 };
        let ex = explorer_tray();
        if !ex.0.is_null() {
            let _ = GetWindowRect(ex, &mut tb);
        }
        s().tray = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, w!("Shell_TrayWnd"), w!(""), WS_POPUP, tb.left, tb.top, tb.right - tb.left, tb.bottom - tb.top, None, None, shell::inst(), None).unwrap_or_default();
        let _ = CreateWindowExW(WINDOW_EX_STYLE(0), w!("TrayNotifyWnd"), PCWSTR::null(), WS_CHILD, 0, 0, 1, 1, s().tray, None, shell::inst(), None);
    }
    // o Shell roda elevado: sem isto o UIPI derruba o WM_COPYDATA (o Shell_NotifyIcon) dos apps comuns, de nível médio
    // (OpenVPN GUI, ShareX, UniKey), e o ícone deles nunca chegava na barra; só os apps de administrador apareciam
    unsafe {
        let _ = ChangeWindowMessageFilterEx(s().tray, WM_COPYDATA, MSGFLT_ALLOW, None);
    }
    crate::apps::ours().push(s().tray);
    copia_taskband();
    if outro_shell_com_bandeja() {
        s().aviso_pendente = true;
        s().aviso_desde = unsafe { GetTickCount() };
        log!("bandeja: esperando o Shell antigo fechar para chamar os ícones");
    } else {
        avisar_apps();
    }
    log!("bandeja: Shell_TrayWnd próprio criado");
}
static SEM_AVISO: AtomicBool = AtomicBool::new(false);
/// no reinício o "TaskbarCreated" de saída não vai (o Lively lê cada aviso como "o Explorer caiu")
pub fn sem_aviso_ao_sair() {
    SEM_AVISO.store(true, Ordering::Relaxed);
}
pub fn stop() {
    if s().tray.0.is_null() {
        return;
    }
    unsafe {
        let _ = DestroyWindow(s().tray);
    }
    s().tray = HWND::default();
    if !SEM_AVISO.load(Ordering::Relaxed) {
        avisar_apps();
    }
}
pub fn keepalive() {
    unsafe {
        if s().aviso_pendente && (!outro_shell_com_bandeja() || GetTickCount().wrapping_sub(s().aviso_desde) > 15000) {
            log!("bandeja: Shell antigo fechou, chamando os ícones");
            if !s().tray.0.is_null() {
                let _ = SetWindowPos(s().tray, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
            avisar_apps();
        }
        if !s().tray.0.is_null() && FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()).unwrap_or_default() != s().tray {
            let _ = SetWindowPos(s().tray, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
        copia_taskband();
        // PR #461 (Enesuygurs): ícones de janelas que morreram sem NIM_DELETE (app fechado à força, ou o DELETE foi à
        // barra do Windows) ficavam na lista como fantasmas até alguém clicar neles. A cada 2 s
        static LIMPEZA: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let agora = GetTickCount();
        if !s().tray.0.is_null() && agora.wrapping_sub(LIMPEZA.load(Ordering::Relaxed)) > 2000 {
            LIMPEZA.store(agora, Ordering::Relaxed);
            let antes = s().icons.len();
            s().icons.retain(|c| {
                let viva = IsWindow(c.hwnd).as_bool();
                if !viva && !c.icon.0.is_null() {
                    let _ = DestroyIcon(c.icon);
                }
                viva
            });
            let tirados = antes - s().icons.len();
            if tirados > 0 {
                log!("bandeja: {tirados} ícone(s) de janela fechada removido(s)");
                if let Some(f) = &s().changed {
                    f();
                }
                crate::ilha::privacidade_mudou();
            }
        }
    }
}
fn send_icon(c: &TrayIcon, versao: u32, ev: u32, p: POINT) {
    let (w_, l) = if versao >= 4 { (WPARAM(((p.x as u16 as u32) | (p.y as u16 as u32) << 16) as usize), makelparam(ev as i32, c.uid as i32)) } else { (WPARAM(c.uid as usize), LPARAM(ev as isize)) };
    unsafe {
        let _ = SendNotifyMessageW(c.hwnd, c.callback, w_, l);
    }
}
/// a mensagem de retorno de um ícone na barra escondida do próprio Explorador. Os ícones do Windows (volume, rede,
/// bateria) chegam aqui só pelo MODIFY, sem ela, e não respondem ao TaskbarCreated (o Explorador acha que é ele a barra);
/// mas a barra dele, escondida, guarda a mensagem de cada botão (TRAYDATA no dwData do TBBUTTON)
fn retorno_no_explorador(hwnd: HWND, uid: u32) -> u32 {
    use comum::windows::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use comum::windows::Win32::System::Memory::*;
    unsafe {
        let mut barra = HWND::default();
        loop {
            barra = FindWindowExW(None, barra, w!("Shell_TrayWnd"), PCWSTR::null()).unwrap_or_default();
            if barra.0.is_null() {
                return 0;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(barra, Some(&mut pid));
            if crate::apps::exe_of_pid(pid).to_lowercase().ends_with("\\explorer.exe") {
                break;
            }
        }
        let mut barras: Vec<HWND> = Vec::new();
        unsafe extern "system" fn junta(h: HWND, l: LPARAM) -> BOOL {
            if shell::class_name(h) == "ToolbarWindow32" {
                (*(l.0 as *mut Vec<HWND>)).push(h);
            }
            TRUE
        }
        let _ = EnumChildWindows(barra, Some(junta), LPARAM(&mut barras as *mut _ as isize));
        if barras.is_empty() {
            return 0; // a barra do Windows 11 não tem a ToolbarWindow32: fica o caminho de antes
        }
        let mut pid = 0;
        GetWindowThreadProcessId(barra, Some(&mut pid));
        let Ok(proc_) = OpenProcess(PROCESS_VM_OPERATION | PROCESS_VM_READ | PROCESS_VM_WRITE | PROCESS_QUERY_INFORMATION, false, pid) else { return 0 };
        let mem = VirtualAllocEx(proc_, None, 4096, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
        let mut achado = 0u32;
        if !mem.is_null() {
            // roda na thread da barra (o clique): 300 ms no total, um Explorador lento não segura o clique
            let prazo = std::time::Instant::now() + std::time::Duration::from_millis(300);
            'fora: for tb in barras {
                let mut n = 0usize;
                if SendMessageTimeoutW(tb, 0x0418 /* TB_BUTTONCOUNT */, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 200, Some(&mut n)).0 == 0 {
                    continue;
                }
                for i in 0..n.min(256) {
                    if std::time::Instant::now() >= prazo {
                        break 'fora;
                    }
                    let mut r = 0usize;
                    if SendMessageTimeoutW(tb, 0x0417 /* TB_GETBUTTON */, WPARAM(i), LPARAM(mem as isize), SMTO_ABORTIFHUNG, 100, Some(&mut r)).0 == 0 || r == 0 {
                        continue;
                    }
                    let mut botao = [0u8; 32];
                    if ReadProcessMemory(proc_, mem, botao.as_mut_ptr() as *mut c_void, 32, None).is_err() {
                        continue;
                    }
                    let dados = usize::from_le_bytes(botao[16..24].try_into().unwrap());
                    let mut td = [0u8; 16];
                    if dados == 0 || ReadProcessMemory(proc_, dados as *const c_void, td.as_mut_ptr() as *mut c_void, 16, None).is_err() {
                        continue;
                    }
                    let h = usize::from_le_bytes(td[0..8].try_into().unwrap());
                    let u = u32::from_le_bytes(td[8..12].try_into().unwrap());
                    if h == hwnd.0 as usize && u == uid {
                        achado = u32::from_le_bytes(td[12..16].try_into().unwrap());
                        break 'fora;
                    }
                }
            }
            let _ = VirtualFreeEx(proc_, mem, 0, MEM_RELEASE);
        }
        let _ = CloseHandle(proc_);
        achado
    }
}
fn despachar_clique(c: &TrayIcon, versao: u32, button: u32, p: POINT) {
    if button == WM_LBUTTONUP {
        send_icon(c, versao, WM_LBUTTONDOWN, p);
        send_icon(c, versao, WM_LBUTTONUP, p);
        if versao >= 3 {
            send_icon(c, versao, NIN_SELECT, p);
        }
    } else if versao >= 4 {
        // Um único pedido de menu: alguns apps tratam tanto RBUTTONUP como CONTEXTMENU.
        send_icon(c, versao, WM_CONTEXTMENU, p);
    } else {
        send_icon(c, versao, WM_RBUTTONDOWN, p);
        send_icon(c, versao, WM_RBUTTONUP, p);
    }
}

pub fn click(i: usize, button: u32, alvo: Alvo) {
    let Some(c) = s().icons.get(i).cloned() else { return };
    unsafe {
        if !IsWindow(c.hwnd).as_bool() {
            remover_icone(&mut s().icons, i);
            if let Some(f) = &s().changed {
                f();
            }
            return;
        }
        let mut c = c;
        if c.callback == 0 {
            // o ícone entrou sem a mensagem de retorno (pelo MODIFY, sem NIF_MESSAGE): o clique ia como WM_NULL e nada
            // acontecia. Os do Windows (volume, rede) ela está na barra escondida do Explorador; os outros, o TaskbarCreated
            // só para a janela dele faz o app mandar o NIM_ADD completo e o próximo clique vale
            let r = retorno_no_explorador(c.hwnd, c.uid);
            if r == 0 {
                let _ = PostMessageW(c.hwnd, RegisterWindowMessageW(w!("TaskbarCreated")), WPARAM(0), LPARAM(0));
                log!("bandeja: {} sem a mensagem de retorno; pedido o ícone de novo", shell::class_name(c.hwnd));
                return;
            }
            log!("bandeja: {} com a mensagem de retorno da barra do Explorador ({r:#x})", shell::class_name(c.hwnd));
            c.callback = r;
            if let Some(x) = s().icons.get_mut(i) {
                x.callback = r;
            }
        }
        let mut pid = 0;
        GetWindowThreadProcessId(c.hwnd, Some(&mut pid));
        // o AllowSetForegroundWindow só vale se este processo recebeu a última entrada: uma tecla sem uso (0xE8) garante
        // isso, e o app consegue pôr o menu ou a janela dele na frente (antes às vezes abria atrás ou fechava na hora)
        keybd_event(0xE8, 0, KEYBD_EVENT_FLAGS(0), 0);
        keybd_event(0xE8, 0, KEYEVENTF_KEYUP, 0);
        let _ = AllowSetForegroundWindow(pid);
        let left = button == WM_LBUTTONUP;
        let Some(atual) = s().icons.get_mut(i).filter(|x| (x.hwnd, x.uid, x.guid) == (c.hwnd, c.uid, c.guid)) else { return };
        atual.ancora = Some((alvo.rect, GetTickCount()));
        // os ícones do próprio Windows (volume, rede, bateria) falam a versão 4 mesmo quando a mensagem dela não chegou
        let versao = if c.version == 0 && crate::apps::exe_of_pid(pid).to_lowercase().ends_with("\\explorer.exe") { 4 } else { c.version };
        if !left {
            // como a barra do Windows: o dono do ícone na frente antes do menu dele, senão o menu some no primeiro clique fora
            let _ = SetForegroundWindow(c.hwnd);
        }
        crate::menus::clique_bandeja(pid, (!left).then_some(alvo.ponto));
        if !left {
            log!("bandeja: pedido de menu pid {pid}, v{versao}, {}", if versao >= 4 { "WM_CONTEXTMENU" } else { "WM_RBUTTONUP" });
        }
        despachar_clique(&c, versao, button, alvo.ponto);
    }
}

#[cfg(test)]
mod menu_tests {
    use super::*;

    #[test]
    fn posicao_do_mouse_e_do_teclado_em_dois_monitores() {
        let origem = POINT { x: -1800, y: -120 };
        for k in [1.0, 1.25, 1.5, 2.0] {
            let mouse = Alvo::novo(origem, k, (28.0, 28.0), 24.0, Some(POINT { x: 23, y: 29 }));
            let teclado = Alvo::novo(origem, k, (28.0, 28.0), 24.0, None);
            assert_eq!((mouse.ponto.x, mouse.ponto.y), (-1777, -91));
            let r = teclado.rect;
            assert_eq!(mouse.rect, r);
            assert_eq!(teclado.ponto.x, (r.left + r.right) / 2);
            assert_eq!(teclado.ponto.y, (r.top + r.bottom) / 2);
            let xy = resposta(1, r).unwrap().0;
            assert_eq!((xy as i16 as i32, (xy >> 16) as i16 as i32), (r.left, r.top));
            let wh = resposta(2, r).unwrap().0;
            assert_eq!((wh as u16, (wh >> 16) as u16), ((24.0 * k) as u16, (24.0 * k) as u16));
            assert!(resposta(0, r).is_none());
        }
    }

    #[test]
    fn retangulo_independente_por_icone_e_temporario() {
        let mut icons = [TrayIcon::default(), TrayIcon::default()];
        let r = RECT { left: 44, top: -50, right: 92, bottom: -2 };
        icons[0].ancora = Some((r, u32::MAX - 99));
        icons[0].uid = 79;
        icons[1].uid = 80;
        assert_eq!(recente(solicitado(&icons, 0, 79, GUID::zeroed()).unwrap(), 10), Some(r));
        assert!(recente(solicitado(&icons, 0, 80, GUID::zeroed()).unwrap(), 10).is_none());
        assert!(recente(&icons[0], 1900).is_none());
        icons[1].uid = 79;
        icons[0].guid = GUID::from_u128(1);
        icons[1].guid = GUID::from_u128(2);
        assert!(solicitado(&icons, 0, 79, GUID::zeroed()).is_none());
        assert!(solicitado(&icons, 0, 79, GUID::from_u128(3)).is_none());
        assert_eq!(solicitado(&icons, 99, 123, icons[1].guid).unwrap().guid, icons[1].guid);
    }

    #[test]
    #[ignore = "requer uma janela de mensagens no desktop"]
    fn um_menu_por_clique_na_janela_do_app() {
        use comum::windows::Win32::System::LibraryLoader::GetModuleHandleW;
        const CALLBACK: u32 = WM_APP + 301;
        thread_local! {
            static RECEBIDOS: std::cell::RefCell<Vec<(usize, isize)>> = const { std::cell::RefCell::new(Vec::new()) };
        }
        unsafe extern "system" fn receber(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            if m == CALLBACK {
                RECEBIDOS.with(|v| v.borrow_mut().push((w.0, l.0)));
                return LRESULT(0);
            }
            DefWindowProcW(h, m, w, l)
        }
        unsafe {
            let nome = w!("WacOS_Teste_MenuBandeja");
            let inst = HINSTANCE(GetModuleHandleW(None).unwrap().0);
            let classe = WNDCLASSW { hInstance: inst, lpszClassName: nome, lpfnWndProc: Some(receber), ..Default::default() };
            assert_ne!(RegisterClassW(&classe), 0);
            let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), nome, w!(""), WINDOW_STYLE(0), 0, 0, 0, 0, HWND_MESSAGE, None, inst, None).unwrap();
            let c = TrayIcon { hwnd, uid: 80, callback: CALLBACK, ..Default::default() };
            let pt = POINT { x: -1220, y: -43 };
            for v in [0, 3, 4] {
                for _ in 0..100 {
                    despachar_clique(&c, v, WM_RBUTTONUP, pt);
                    let eventos = RECEBIDOS.with(|e| e.take());
                    if v >= 4 {
                        assert_eq!(eventos.len(), 1);
                        let (w, l) = eventos[0];
                        assert_eq!((w as i16 as i32, (w >> 16) as i16 as i32), (pt.x, pt.y));
                        assert_eq!((l as u16 as u32, (l >> 16) as u16 as u32), (WM_CONTEXTMENU, c.uid));
                    } else {
                        assert_eq!(eventos, [(80, WM_RBUTTONDOWN as isize), (80, WM_RBUTTONUP as isize)]);
                    }
                }
                despachar_clique(&c, v, WM_LBUTTONUP, pt);
                let mut esperado = vec![WM_LBUTTONDOWN, WM_LBUTTONUP];
                if v >= 3 { esperado.push(NIN_SELECT); }
                assert_eq!(RECEBIDOS.with(|e| e.take()).iter().map(|&(_, l)| l as u16 as u32).collect::<Vec<_>>(), esperado);
            }
            DestroyWindow(hwnd).unwrap();
            UnregisterClassW(nome, inst).unwrap();
        }
    }
}
