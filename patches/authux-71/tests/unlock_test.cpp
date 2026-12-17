// Isolated UI test. Extract the production functions with extract.py.
// No Windows session, keyboard hook, password or fingerprint data.
#include <cassert>
#include <cstdio>
#include <type_traits>
#include "macunlock.h"
using BOOLEAN = bool;
using HRESULT = int;
#define SUCCEEDED(x) ((x)>=0)
bool sawAmbiguous=false,sawPending=false,sawMissing=false;
#include <cwchar>
void MacCompLog(const wchar_t* m) {
    sawAmbiguous |= !wcscmp(m,L"unlock list: ambiguous previous account");
    sawPending |= !wcscmp(m,L"unlock list: authentication pending");
    sawMissing |= !wcscmp(m,L"unlock list: previous account missing");
}
void MacLog(const wchar_t*) {}
constexpr bool FALSE = false, TRUE = true;
constexpr int SM_REMOTESESSION=1, GA_ROOT=2;
using HWND=void*;
using UINT=unsigned;
#define FAILED(expr) ((expr)<0)
#define LOG_IF_FAILED(expr) (void)(expr)
struct OpaqueId { int id=0; };
namespace Wrappers {struct HString {
    OpaqueId value{};
    OpaqueId* ReleaseAndGetAddressOf() {return &value;}
    int Get() const {return value.id;}
};}
bool WindowsIsStringEmpty(int k){return k==0;}
int WindowsCompareStringOrdinal(int a,int b,int* cmp){*cmp=a-b;return 0;}
bool remote=false;
int GetSystemMetrics(int){return int(remote);}
struct IInspectable {virtual ~IInspectable()=default;};
template<class T> struct ComPtr {
    T* p=nullptr;
    T* Get()const{return p;}
    T** operator&(){return &p;}
    T* operator->()const{return p;}
    explicit operator bool() const {return p!=nullptr;}
    template<class U> int As(U** other)const { *other=dynamic_cast<U*>(p);return *other?0:-1; }
};
namespace LCPD {
enum BioFeedbackState {Idle,Busy,Error};
struct ICredentialGroup : IInspectable {
    bool pending=false;
    int get_IsAutoSubmitPending(bool* p){*p=pending;return 0;}
};
struct IUser : ICredentialGroup {
    int id=4;
    bool logged=true, passwordless=false, fail=false;
    int get_Sid(OpaqueId* o){o->id=id;return fail?-1:0;}
    int get_IsLoggedIn(bool* o){*o=logged;return 0;}
    int get_IsLocalNoPasswordUser(bool* o){*o=passwordless;return 0;}
};}
namespace MacInput {
bool BioIdle(LCPD::BioFeedbackState s){return s!=LCPD::Busy;}
}
namespace WFC {
template<class T> struct IVector {
    UINT count=1;
    IInspectable* item=nullptr; IInspectable* extra[3]{};
    int get_Size(UINT* c){*c=count;return 0;}
    int GetAt(int i,IInspectable** o){assert(i>=0 && unsigned(i)<count && i<4);*o=i?extra[i-1]:item;return *o?0:-1;}
};
template<class T> struct IObservableVector : IVector<T> {};
}
namespace LC {constexpr int LogonUIRequestReason_LogonUIUnlock=1;}
struct Model {
    WFC::IObservableVector<IInspectable*> users;
    IInspectable* selected=nullptr;
    bool refuse=false;
    int checks=0;
    LCPD::BioFeedbackState bio=LCPD::Idle;
    bool* cancel=nullptr;
    int get_CurrentBioFeedbackState(LCPD::BioFeedbackState* p){*p=bio;if(cancel)*cancel=false;return 0;}
    IInspectable* expected=nullptr;int calls=0;
    int get_UsersAndV1Credentials(WFC::IObservableVector<IInspectable*>** out) {++checks;*out=&users;return 0;}
    int get_SelectedUserOrV1Credential(IInspectable** out){*out=selected;return 0;}
    int put_SelectedUserOrV1Credential(IInspectable* p){
        assert(!selected && p && p==expected); ++calls;
        if(refuse)return -1;
        selected=p;return 0;
    }
};
struct Pending {
    bool active=true;
    explicit operator bool()const{return active;}
    bool get()const{return active;}
};
enum class LogonView {UserSelection,SelectedCredential,Status};
struct LogonViewManager { using LogonView=::LogonView;
    ComPtr<Model> m_credProvDataModel;
    LogonView m_currentViewType=LogonView::UserSelection;
    int m_currentReason=1;
    bool m_webDialogDismissTrigger=false;
    Pending m_requestCredentialsComplete;
    bool m_macUnlockRetried=false;
    unsigned m_macListTicks=0;
    bool m_macBuildingView=false;
    Wrappers::HString m_macUnlockSid;
    int redraws=0;
    HRESULT ShowCredentialView(bool refreshOnly){
        assert(refreshOnly && m_macUnlockRetried && m_credProvDataModel->selected);
        ++redraws;return 0;
    }
    unsigned m_macListRevision=1;
    int refreshQueued=0;
    void MacQueueTileSync(IInspectable* p,unsigned epoch,bool autoTile){
        assert(p==m_credProvDataModel->expected && epoch==m_macListRevision && autoTile);
        ++refreshQueued;
    }
    void MacRestoreUnlockTile();
};

struct Element {
    Element* parent=nullptr;
    bool visible=true;
    int pos=0, focusCalls=0;
    Element* GetParent(){return parent;}
    bool GetVisible(){return visible;}
    int GetLayoutPos(){return pos;}
    void SetKeyFocus(){++focusCalls;}
};
struct UserList:Element {
    bool m_UserListSelector=true;
    int visibleTiles=1;
    Element* active=nullptr;
    Element* GetZoomedTile(){return active;}
    int MacVisibleTiles(){return visibleTiles;}
};
struct CLogonFrame {
    static CLogonFrame* GetSingleton();
    ComPtr<LogonViewManager> m_consoleUIManager;
    void MacCheckUnlockList();
    bool unlock=true;
    bool MacNoBloqueio(){return unlock;}
    HWND GetHWND(){return this;}
    UserList* m_LogonUserList=nullptr;
    UserList* m_activeUserList=nullptr;
    Element* m_CurrentWindow=nullptr;
};
struct Edit {HWND hwnd=nullptr; Element* el=nullptr;};
Edit g_macEdits[4];
CLogonFrame frameInstance;
CLogonFrame* CLogonFrame::GetSingleton(){return &frameInstance;}
bool g_macPedidoLista=false, g_macStatus=false, g_macSeguranca=false;
bool menu=false, alert=false, listOpen=true;
bool MacCompMenuOpen(){return menu;}
bool MacCompAlertOpen(){return alert;}
bool MacListaAberta(){return listOpen;}
HWND disabled=nullptr, hidden=nullptr, focus=nullptr, activeRoot=&frameInstance;
bool IsWindow(HWND w){return w!=nullptr;}
bool IsWindowVisible(HWND w){return w!=hidden;}
bool IsWindowEnabled(HWND w){return w!=disabled;}
HWND GetActiveWindow(){return activeRoot;}
HWND GetAncestor(HWND,int){return &frameInstance;}
HWND GetFocus(){return focus;}
#include "unlock_functions.inc"

int main(){
    UserList accounts;
    frameInstance.m_CurrentWindow=frameInstance.m_activeUserList=frameInstance.m_LogonUserList=&accounts;
    for(int test=0;test<63;++test) {
        Model model;
        LogonViewManager manager;
        manager.m_credProvDataModel.p=&model;
        frameInstance.m_consoleUIManager.p=&manager;
        accounts.visibleTiles=1;
        accounts.m_UserListSelector=true;
        hidden=nullptr;
        LCPD::IUser last,candidate,refreshed,otherUser;otherUser.id=67;otherUser.logged=false;
        IInspectable provider;
        model.expected=model.users.item=&candidate;
        remote=menu=alert=g_macPedidoLista=g_macStatus=g_macSeguranca=false;
        listOpen=true;
        frameInstance.unlock=true;
        switch(test) {
            case 0: break;
            case 1: model.refuse=true; break;
            case 2: candidate.id=42;break;
            case 3: last.id=candidate.id=0;break;
            case 4: candidate.logged=false;break;
            case 5: candidate.passwordless=true;break;
            case 6: model.users.count=2;break;
            case 7: model.users.count=0;break;
            case 8: model.selected=&candidate;break;
            case 9: candidate.fail=true;break;
            case 10: model.users.item=&provider;break;
            case 11: manager.m_currentReason=0;break;
            case 12: manager.m_webDialogDismissTrigger=true;break;
            case 13: manager.m_requestCredentialsComplete.active=false;break;
            case 14: manager.m_macUnlockRetried=true;break;
            case 15: manager.m_currentViewType=LogonView::Status;break;
            case 16: menu=true;break;
            case 17: alert=true;break;
            case 18: remote=true;break;
            case 19: g_macPedidoLista=true;break;
            case 20: g_macStatus=true;break;
            case 21: g_macSeguranca=true;break;
            case 22: frameInstance.unlock=false;break;
            case 23: listOpen=false;break;
            case 24: model.bio=LCPD::Busy;break;
            case 25: candidate.pending=true;break;
            case 26: model.selected=&last;break;
            case 27: accounts.visibleTiles=2;model.users.count=2;model.users.extra[0]=&refreshed;break;
            case 28: manager.m_macBuildingView=true;break;
            case 29: accounts.m_UserListSelector=false;break;
            case 30: hidden=&frameInstance;break;
            case 31: model.cancel=&manager.m_requestCredentialsComplete.active;break;
            case 32: manager.m_currentViewType=LogonView::SelectedCredential;break;
            case 33: manager.m_currentViewType=LogonView::SelectedCredential;model.selected=&candidate;break;
            case 34: model.bio=LCPD::Error;break;
            case 35: model.users.count=0;break;
            case 36: model.bio=LCPD::Busy;break;
            case 37: break;
            case 38: candidate.id=0;break;
            case 39: last.id=0;break;
            case 40: break;
            case 41: break;
            case 42: model.selected=&candidate;candidate.id=48;break;
            case 43: model.selected=&refreshed;break;
            case 44: model.selected=&refreshed;refreshed.id=5;break;
            case 45: model.selected=&refreshed;refreshed.pending=true;break;
            case 46: model.selected=&refreshed;refreshed.logged=false;break;
            case 47: model.selected=&refreshed;refreshed.passwordless=true;break;
            case 48: model.selected=&refreshed;candidate.logged=false;break;
            case 49: case 50: case 51: case 52: case 53: case 54: case 55: case 56:
            case 57: case 58: case 59: case 60: case 61: case 62:
                model.users.count=3;accounts.visibleTiles=3;
                model.users.item=&provider;
                model.users.extra[0]=&otherUser;
                model.users.extra[1]=&candidate;
                if(test==50)model.selected=&candidate;
                if(test==51)model.selected=&otherUser;
                if(test==52)g_macPedidoLista=true;
                if(test==53)model.users.extra[0]=&refreshed;
                if(test==54)manager.m_currentReason=0;
                if(test==55)candidate.logged=false;
                if(test==56)last.id=0;
                if(test==57)model.bio=LCPD::Busy;
                if(test==58)model.users.extra[1]=nullptr;
                if(test==59)model.users.count=2;
                if(test==60)model.refuse=true;
                if(test==61)model.selected=&provider;
                if(test==62)model.selected=&refreshed;
                break;
        }
        manager.m_macUnlockSid.value.id=last.id;
        // A rebuild can invalidate the original IUser before the tick.
        last.fail=true;
        frameInstance.MacCheckUnlockList();
        assert(!model.calls && !manager.redraws && !model.checks);
        if(test==37)listOpen=false;
        if(test==40)g_macPedidoLista=true;
        if(test==41)manager.m_currentViewType=LogonView::Status;
        for(int tick=2;tick<=50;++tick){
            if(tick==4 && test==35)model.users.count=1;
            if(tick==8 && test==36)model.bio=LCPD::Idle;
            frameInstance.MacCheckUnlockList();
        }
        assert(model.calls==((test<2 || test==32 || test==34 || test==35 || test==36 || test==49 || test==60)?1:0));
        assert(manager.redraws==((test==8 || test==33 || test==43 || test==50 || test==62)?1:0));
        assert(model.checks<=3);
        assert(manager.refreshQueued==(model.calls==1 && !model.refuse ? 1:0));
        if(!test)assert(model.selected==&candidate);
        if(test==35)assert(model.checks==2);
        if(test==36)assert(model.checks==3);
    }
    assert(sawAmbiguous && sawPending && sawMissing);
    Element tile, other, group{&tile}, first{&group}, second{&group}, stale{&other};
    g_macEdits[0]={&stale,&stale};
    g_macEdits[1]={&first,&first};
    g_macEdits[2]={&second,&second};
    accounts.active=&tile;
    for(int test=0;test<17;++test){
        first.focusCalls=second.focusCalls=stale.focusCalls=0;
        activeRoot=&frameInstance;
        focus=disabled=hidden=nullptr;
        menu=alert=g_macStatus=g_macSeguranca=listOpen=false;
        accounts.visibleTiles=1;
        accounts.active=&tile;
        group.visible=tile.visible=true;
        group.pos=0;
        frameInstance.m_CurrentWindow=&accounts;
        switch(test){
            case 0:break;
            case 1:hidden=&first;break;
            case 2:disabled=&first;break;
            case 3:focus=&second;break;
            case 4:menu=true;break;
            case 5:alert=true;break;
            case 6:g_macStatus=true;break;
            case 7:g_macSeguranca=true;break;
            case 8:listOpen=true;break;
            case 9:accounts.visibleTiles=2;break;
            case 10:accounts.active=nullptr;break;
            case 11:group.visible=false;break;
            case 12:group.pos=-3;break;
            case 13:frameInstance.m_CurrentWindow=&other;break;
            case 14:activeRoot=nullptr;break;
            case 15:tile.visible=false;break;
            case 16:disabled=&first;hidden=&second;break;
        }
        if(test==3)assert(MacUnlockEdit()==&second);
        MacFocusUnlockEdit();
        assert(first.focusCalls==(test==0?1:0));
        assert(second.focusCalls==(test==1||test==2?1:0));
        assert(stale.focusCalls==0);
    }
    puts("PASS 63 list scenarios (50 ticks each, including delayed readiness, stale user, same selection, Hello busy, refusals), 17 edit/focus scenarios");
}
