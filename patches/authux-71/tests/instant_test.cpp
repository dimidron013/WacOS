// Compile the production UI functions with isolated controls and no OS calls.
#include <cassert>
#include <cstdio>
#include <initializer_list>
using HWND = bool;
using DWORD = unsigned long;
template<class T> using ComPtr=T*;
namespace LC {constexpr int LogonUIRequestReason_LogonUILogon=1;}
bool visible=true,g_macStatus=false,g_macSeguranca=false,alert=false,menu=false,list=false;
bool g_macRevealed=false,g_macPedidoLista=true,g_macCompOk=true,editReady=false,enabled=true;
int drawn=0,ready=0,placed=0;
float g_macPillAlpha=0.f;
bool IsWindowVisible(bool v){return v;}
bool MacCompAlertOpen(){return alert;}
bool MacCompMenuOpen(){return menu;}
bool MacListaAberta(){return list;}
bool MacVisibleEdit(){return editReady;}
bool IsWindowEnabled(HWND e){return e && enabled;}
void MacLog(const wchar_t*,...){}
void MacHideLinks(){}
DWORD GetTickCount(){return 0;}
void MacApplyOffset(float dy,float dx){assert(dx==0 && dy==0); ++drawn;}
void DeleteFileW(const wchar_t*){++ready;}
struct LogonViewManager {
    bool m_macHasNextMethod=true;
    int calls=0;
    void MacNextMethod(bool select){assert(select);++calls;}
} testManager;
struct TileList {
    bool m_UserListSelector=true,zoom=true;
    int count=1;
    bool GetZoomedTile(){return zoom;}
    int MacVisibleTiles(){return count;}
} tiles;
struct CLogonFrame {
    int m_currentReason=2;
    TileList *m_LogonUserList=&tiles,*m_CurrentWindow=&tiles,*m_activeUserList=&tiles;
    LogonViewManager *m_consoleUIManager=&testManager;
    bool GetHWND(){return visible;}
    bool MacNoBloqueio(){return m_currentReason==2;}
    static CLogonFrame* GetSingleton();
    void SetBackgroundGraphics(int){}
    bool MacCanChangeMethod();
    void MacChangeMethod();
} testFrame;
CLogonFrame* CLogonFrame::GetSingleton(){return &testFrame;}
enum Prop {BlackOpacity,LimpoOpacity,BlockOpacity,PillOpacity};
struct Tween {Prop prop;bool on;};
Tween g_tw[]={{BlackOpacity,true},{LimpoOpacity,true},{BlockOpacity,true},{PillOpacity,true}};
struct V3 {float x,y,z;};
struct Visual {float opacity=0;void Opacity(float v){opacity=v;} void Scale(V3){} void Offset(V3){}};
struct Scene {bool ok=true,visible=true,revealed=false,caret=false; Visual block,pill,avatar,hint,name;} g;
void MacCompBusy(bool){}
void Place(){++placed;}
void MacCompCaret(bool v){g.caret=v;}
void MacCompReveal(bool);
#include "instant.inc"
int main(){
    auto show=[](){MacReveal(L"test");};
    show();assert(!g_macRevealed && !ready);
    assert(testFrame.MacCanChangeMethod()); // a method without an edit may offer another one
    editReady=true;enabled=false;show();assert(!g_macRevealed);enabled=true;
    for(auto gate:{&g_macStatus,&g_macSeguranca,&alert,&menu,&list}){
        *gate=true;show();testFrame.MacChangeMethod();
        assert(!g_macRevealed && !ready && !drawn && !testManager.calls);
        *gate=false;
    }
    show();
    assert(g_macRevealed && !g_macPedidoLista && ready==1 && drawn==1 && g_macPillAlpha==1);
    assert(g.revealed && g.block.opacity==1 && g.pill.opacity==1 && g.hint.opacity==0 && g.caret);
    assert(g_tw[0].on && g_tw[1].on && !g_tw[2].on && !g_tw[3].on);
    show();assert(ready==1 && drawn==1 && placed==1);
    MacCompReveal(false);assert(!g.caret && g.pill.opacity==0 && g.hint.opacity==1);
    g_macRevealed=false;g_macCompOk=false;g_macPillAlpha=0;show();
    assert(g_macRevealed && drawn==2 && g_macPillAlpha==1);
    for(auto gate:{&visible,&tiles.m_UserListSelector,&tiles.zoom,&testManager.m_macHasNextMethod}){
        *gate=false;testFrame.MacChangeMethod();assert(!testManager.calls);*gate=true;
    }
    tiles.count=2;testFrame.MacChangeMethod();tiles.count=1;
    testFrame.m_currentReason=3;testFrame.MacChangeMethod();testFrame.m_currentReason=2;
    testFrame.m_CurrentWindow=nullptr;testFrame.MacChangeMethod();testFrame.m_CurrentWindow=&tiles;
    testFrame.m_activeUserList=nullptr;testFrame.MacChangeMethod();testFrame.m_activeUserList=&tiles;
    testFrame.m_consoleUIManager=nullptr;testFrame.MacChangeMethod();testFrame.m_consoleUIManager=&testManager;
    assert(!testManager.calls);
    testFrame.MacChangeMethod();testFrame.m_currentReason=1;testFrame.MacChangeMethod();assert(testManager.calls==2);
    puts("PASS immediate reveal, delayed edit, disabled edit, retries, focus guards, compositor, fade, fallback, F6 routing and method availability");
}
