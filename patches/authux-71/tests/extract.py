from pathlib import Path
import sys
a=Path(sys.argv[1])
def part(name,start):
    t=(a/name).read_text(encoding="utf-8")
    n=t.index(start)
    return t[n:t.index("\n}",n)+2]+"\n"
s=part("logonframe.cpp","bool MacUnlockListRequested()\n{")
s+=part("logonviewmanager.cpp","void LogonViewManager::MacRestoreUnlockTile")
s+=part("logonframe.cpp","void CLogonFrame::MacCheckUnlockList()")
assert all(q not in s for q in ["->Submit(", "put_Content", "get_Content", "GetWindowText", "SendInput", "SendMessage", "ShowWindow("])
s+=part("logonframe.cpp","static HWND MacUnlockEdit()\n{")
s+=part("logonframe.cpp","static void MacFocusUnlockEdit()\n{")
Path(__file__).with_name("unlock_functions.inc").write_text(s,encoding="utf-8")


p=part("logonviewmanager.cpp","HRESULT LogonViewManager::MacNextMethod(bool select)")
Path(__file__).with_name("method-under-test.inc").write_text(p,encoding="utf-8")
u=part("logonframe.cpp","bool CLogonFrame::MacCanChangeMethod()")
u+=part("logonframe.cpp","void CLogonFrame::MacChangeMethod()")
u+=part("logonframe.cpp","void MacReveal(const wchar_t* why)\n{")
t=(a/"maccomp.cpp").read_text(encoding="utf-8")
n=t.index("\tvoid StopFieldAnimations()")
u+=t[n:t.index("\n\t}",n)+3]+"\n"
u+=part("maccomp.cpp","void MacCompReveal(bool reveal)")
f=(a/"logonframe.cpp").read_text(encoding="utf-8")
o=(a/"macoverlay.inl").read_text(encoding="utf-8")
v=(a/"logonviewmanager.cpp").read_text(encoding="utf-8")
i=(a/"macidioma.h").read_text(encoding="utf-8")
assert all(q not in f+o+t+i for q in ["g_macShownAt","MacBarAction(4)","mask |= 16","MT_OutroMetodo","g.method","MacAnimate(1)","StopAll()"])
assert f.count("wParam == VK_F6")==1 and 'wParam == VK_F6 && !(lParam & 0xC0000000)' in f
assert 'current->MacChangeMethod();' in f
assert 'MacReveal(L"campo pronto");' in v and 'MacReveal(L"campo disponível");' in o
assert 'if (!g.ok || g.revealed || agora > g_entradaAte)' in t and 'if (g.visible && !g.revealed)' in t
assert 'SetTimer(' not in u and 'Animate(' not in u
Path(__file__).with_name("instant.inc").write_text(u,encoding="utf-8")


s=part("maccomp.cpp","bool MacCompFieldReady(const RECT& target)")
s+=part("macoverlay.inl","static void MacSyncNativeEdit(HWND edit, bool painted)")
Path(__file__).with_name("recovery.inc").write_text(s,encoding="utf-8")
r=(a/"restrictededit.cpp").read_text(encoding="utf-8")
assert "SetPasswordCharacter(0x25CF)" in r and "bIsPasswordEdit ? 255 : 0" in r
assert "g.pillPainted = Draw(g.pillS" in t and "return SUCCEEDED(interop->EndDraw());" in t
assert "g_macLayerPainted = UpdateLayeredWindow" in o and "MacSyncNativeEdit(edit, painted);" in o


s=part("DefaultSelector.cpp","HRESULT DefaultSelector::get_UseLastLoggedOnProvider(BOOLEAN* value)")
Path(__file__).with_name("preference.inc").write_text(s,encoding="utf-8")


z=part('logonviewmanager.cpp','void LogonViewManager::MacReviewUnlockInput()')
z+=part('logonframe.cpp','bool CLogonFrame::MacCanReviewInput()')
z+=part('logonframe.cpp','void CLogonFrame::MacCheckUnlockField()')
z+=part('usertileelement.cpp','bool CDUIUserTileElement::MacRestoreInputPath()')
assert 'm_macKeepChoice = true' in p
assert all(k not in z+(a/'macinput.h').read_text(encoding="utf-8") for k in ['get_Content','->Submit(', 'put_Content','GetWindowText','SendMessage','ShowWindow('])
Path(__file__).with_name('hello.inc').write_text(z,encoding='utf-8')


assert 'if (list)\n\t\t\thost->MacCheckUnlockList();' in o
assert 'if (!refreshOnly && bautosubmit' in v and 'if (!refreshOnly && guid ==' in v
assert 'm_macUnlockSid.ReleaseAndGetAddressOf()' in v
assert 'self->MacRestoreUnlockTile' not in v

switch=part("logonviewmanager.cpp","void LogonViewManager::MacPresentUserList()")
switch+=part("logonviewmanager.cpp","void LogonViewManager::MacSelectVisibleTile(")
switch+=part("logonviewmanager.cpp","void LogonViewManager::MacQueueTileSync(")
n=v.index("if (selectedUserOrCred.Get() && m_currentReason == LC::LogonUIRequestReason_LogonUILogon")
fragment=v[n:v.index("\n\t}\n\n\tif (selectedUserOrCred.Get())",n)+3]
switch+='bool LogonViewManager::FirstList(ComPtr<IInspectable> selectedUserOrCred, unsigned userCount){\n bool presented=false;\n'+fragment+'\n return false;\n}\n'
switch=switch.replace('return S_OK;', 'return presented;')
assert 'MacPresentUserList();' in fragment and fragment.index('MacPresentUserList();') < fragment.index('BeginInvoke(')
assert 'size == 1 && userCount == 1' not in v
assert 'MacSelectVisibleTile(' in f and 'm_macUnlockSid.ReleaseAndGetAddressOf()' in v
assert 'Windows pediu o AuthUX (DllGetActivationFactory) build=71-switch-r1-20261217' in (a.parent/'dll/dllmain.cpp').read_text(encoding='utf-8')
assert 'field not painted:' in o
assert not any(k in switch for k in ['GetWindowText','put_Content','get_Content','->Submit(', 'SendInput'])
Path(__file__).with_name('switch.inc').write_text(switch,encoding='utf-8')
