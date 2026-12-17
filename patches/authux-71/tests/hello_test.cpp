// UI simulation only. No system window, account, sensor or secret data.
#include <cassert>
#include <cstdio>
#include <cstring>
#include <vector>
#include <cwchar>
#include <cstdint>
using UINT=unsigned;
using DWORD=unsigned;
using HRESULT=int;
using BOOLEAN=bool;
struct GUID {
    uint32_t first;
    uint16_t b{}, c{};
    unsigned char rest[8]{};
    bool operator==(const GUID&)const =default;
};
constexpr GUID CLSID_PasswordCredentialProvider{1};
constexpr GUID hello{0xbec09223,0xb018,0x416d,{0xa0,0xac,0x52,0x39,0x71,0xb6,0x39,0xf5}};
constexpr GUID testNgc{0xd6886603,0x9d2f,0x4eb2,{0xb6,0x67,0x19,0x71,0x04,0x1f,0xa9,0x6b}};
constexpr GUID legacyPin{0xcb82ea12,0x9f71,0x446d,{0x89,0xe1,0x8d,0x09,0x24,0xe1,0x25,0x6e}};
constexpr bool TRUE=true,FALSE=false;
#define FAILED(x) ((x)<0)
#define SUCCEEDED(x) ((x)>=0)
#define IID_PPV_ARGS(x) x
namespace Microsoft::WRL {
template<class T> struct ComPtr{
    T* p=nullptr;
    T* Get()const{return p;}
    T* operator->()const{return p;}
    T** operator&(){return &p;}
    operator bool()const{return p!=nullptr;}
    template<class V> int As(V** a){*a=static_cast<V*>(p);return p?0:-1;}
};
}
using Microsoft::WRL::ComPtr;
namespace WFC{
template<typename T> struct IVector {
    std::vector<T> entries{};
    HRESULT get_Size(UINT* count){*count=static_cast<UINT>(entries.size());return 0;}
    HRESULT GetAt(UINT i,T* out){if(i>=entries.size())return -1;*out=entries[i];return 0;}
    HRESULT IndexOf(T v, UINT* i, BOOLEAN* ok){*ok=false;for(UINT k=0;k<entries.size();++k)if(entries[k]==v){*ok=true;*i=k;}return 0;}
};
template<class T> using IVectorView=IVector<T>;
template<class T> using IObservableVector=IVector<T>;
}
namespace LC{constexpr int LogonUIRequestReason_LogonUIUnlock=1;}
namespace LCPD{
enum CredentialFieldKind{None,CredentialFieldKind_EditText};
enum BioFeedbackState{BioFeedbackState_None,BioFeedbackState_Error,Searching,BioFeedbackState_Authenticated};
struct ICredentialEditField{
    bool masked=true;
    int get_IsPasswordField(BOOLEAN* v){*v=masked;return 0;}
};
struct ICredentialField:ICredentialEditField{
    CredentialFieldKind kind=CredentialFieldKind_EditText;
    bool hidden=false,selected=true,disabled=false,readOnly=false;
    int error=0;
    int get_Kind(CredentialFieldKind* v){*v=kind;return error;}
    int get_IsHidden(BOOLEAN* v){*v=hidden;return 0;}
    int get_IsVisibleInSelectedTile(BOOLEAN* v){*v=selected;return 0;}
    int get_IsInteractiveStateDisabled(BOOLEAN* v){*v=disabled;return 0;}
    int get_IsInteractiveStateReadOnly(BOOLEAN* v){*v=readOnly;return 0;}
    int QueryInterface(ICredentialEditField** v){*v=this;return 0;}
};
struct ICredential{
    GUID provider{};
    bool offered=true;
    int get_IsTileVisible(BOOLEAN* v){*v=offered;return 0;}
    WFC::IVectorView<ICredentialField*> fields{};
    int get_ProviderId(GUID* v){*v=provider;return 0;}
    int get_Fields(WFC::IVectorView<ICredentialField*>** v){*v=&fields;return 0;}
};
using Credential=ICredential;
struct IUser{
    bool signedIn=true,noPassword=false;
    int get_IsLoggedIn(BOOLEAN* v){*v=signedIn;return 0;}
    int get_IsLocalNoPasswordUser(BOOLEAN* v){*v=noPassword;return 0;}
};
struct ICredentialGroup:IUser{
    bool pending=false;
    int writes=0,rc=0,reads=0;
    ICredential *current=nullptr;
    WFC::IVector<Credential*> methods;
    int get_SelectedCredential(ICredential** c){*c=current;return 0;}
    int get_IsAutoSubmitPending(BOOLEAN* v){*v=pending;++reads;return 0;}
    int get_Credentials(WFC::IVector<Credential*>** v){*v=&methods;return 0;}
    int put_SelectedCredential(ICredential* v){++writes;if(!rc)current=v;return rc;}
};
}
using IInspectable=LCPD::ICredentialGroup;
#include "macinput.h"
namespace DirectUI {
struct Element {
    Element* parent=nullptr;
    bool visible=true;
    int layout=-1,changes=0;
    Element* GetParent(){return parent;}
    bool GetVisible(){return visible;}
    int GetLayoutPos(){return layout;}
    void SetVisible(bool v){visible=v;++changes;}
    void SetLayoutPos(int v){layout=v;++changes;}
};
int StrToID(const wchar_t*){return 1;}
}
struct CFieldWrapper {ComPtr<LCPD::ICredentialField> m_dataSourceCredentialField;bool m_isSelectorField=false;};
struct Fields {
    CFieldWrapper* field=nullptr;
    int GetSize(){return 1;}
    int GetAt(int,CFieldWrapper*& v){v=field;return 0;}
};
struct CDUIUserTileElement;
struct List{
    CDUIUserTileElement* zoomed=nullptr;
    int count=1;
    bool m_UserListSelector=true;
    CDUIUserTileElement* GetZoomedTile(){return zoomed;}
    int MacVisibleTiles(){return count;}
};
struct CDUIUserTileElement:DirectUI::Element{
    List* m_owningUserList=nullptr;
    ComPtr<LCPD::ICredential> m_dataSourceCredential;
    Fields fieldsArray;
    DirectUI::Element *editGroup=nullptr;
    DirectUI::Element **m_elementsArray=nullptr,**m_containersArray=nullptr;
    int defer=0;
    bool m_bTileZoomed=true;
    void StartDefer(DWORD* c){*c=1;++defer;}
    void EndDefer(DWORD){--defer;}
    DirectUI::Element* FindDescendent(int){return editGroup;}
    bool MacRestoreInputPath();
};
struct Model{
    IInspectable* account=nullptr;
    LCPD::BioFeedbackState state=LCPD::BioFeedbackState_None;
    bool detach=false;
    int get_SelectedUserOrV1Credential(IInspectable** v){*v=account;return 0;}
    int get_CurrentBioFeedbackState(LCPD::BioFeedbackState* v){*v=state;if(detach)account=nullptr;return 0;}
};
struct LogonViewManager {
    enum class LogonView {SelectedCredential,Status};
    int m_currentReason=1;
    LogonView m_currentViewType=LogonView::SelectedCredential;
    bool m_webDialogDismissTrigger=false,m_requestCredentialsComplete=true,m_macKeepChoice=false,m_macHasNextMethod=true;
    unsigned m_macInputTicks=0;
    ComPtr<LCPD::ICredentialGroup> m_selectedGroup;
    ComPtr<LCPD::ICredential> m_selectedCredential;
    ComPtr<Model> m_credProvDataModel;
    void MacReviewUnlockInput();
};
static bool remote,menu,alert,opened,editing,g_macStatus,g_macSeguranca,g_macPedidoLista;
constexpr int SM_REMOTESESSION=1;
bool GetSystemMetrics(int){return remote;}
bool IsWindowVisible(bool v){return v;}
bool MacListaAberta(){return opened;}
bool MacCompAlertOpen(){return alert;}
bool MacCompMenuOpen(){return menu;}
bool MacUnlockEdit(){return editing;}
void MacCompLog(const wchar_t*){}
struct CLogonFrame{
    static CLogonFrame* GetSingleton();
    bool visible=true,unlock=true;
    bool GetHWND(){return visible;}
    bool MacNoBloqueio(){return unlock;}
    List *m_LogonUserList=nullptr,*m_CurrentWindow=nullptr,*m_activeUserList=nullptr;
    ComPtr<LogonViewManager> m_consoleUIManager;
    bool MacCanReviewInput();
    void MacCheckUnlockField();
} host;
CLogonFrame* CLogonFrame::GetSingleton(){return &host;}
#include "hello.inc"

int main(){
    using namespace LCPD;
    using namespace DirectUI;
    using namespace MacInput;
    assert(IsHello(hello) && IsPin(testNgc) && IsPin(legacyPin) && !IsHello(CLSID_PasswordCredentialProvider));
    for(auto state:{State::NoEdit,State::Unknown,State::Hidden,State::Blocked,State::Ready,State::OtherInput}){
        auto view=ForSelectedEdit(state);
        assert(view.enabled==(state==State::Ready || state==State::OtherInput));
        assert(view.visible==(view.enabled || state==State::Blocked));
    }
    for(int test=0;test<=46;++test){
        remote=menu=alert=opened=editing=g_macStatus=g_macSeguranca=g_macPedidoLista=false;
        ICredentialField input,alt,pinField;
        input.hidden=true;
        ICredential bio{hello},pass{CLSID_PasswordCredentialProvider},pin{testNgc};
        bio.fields.entries={&input};
        pass.fields.entries={&alt};
        pin.fields.entries={&pinField};
        ICredentialGroup group;
        group.current=&bio;group.methods.entries={&bio,&pin,&pass};
        Model model{&group};
        LogonViewManager m;
        m.m_selectedCredential.p=&bio;m.m_selectedGroup.p=&group;m.m_credProvDataModel.p=&model;
        List list;
        host={};host.m_consoleUIManager.p=&m;
        host.m_LogonUserList=host.m_CurrentWindow=host.m_activeUserList=&list;
        CDUIUserTileElement tile;
        list.zoomed=&tile;tile.m_owningUserList=&list;tile.m_dataSourceCredential.p=&bio;
        Element outer{&tile},shared{&outer},box{&shared},middle{&box},edit{&middle},other{nullptr,false,-3};
        shared.visible=false;
        middle.layout=-3;
        tile.editGroup=&shared;
        Element *e=&edit,*c=&box;
        tile.m_elementsArray=&e;tile.m_containersArray=&c;
        CFieldWrapper wrapper{{&input}};
        tile.fieldsArray.field=&wrapper;
        switch(test){
        case 0:break;
        case 1:alt.hidden=true;break;
        case 2:bio.fields.entries.clear();break;
        case 3:input.hidden=false;input.selected=false;break;
        case 4:bio.provider=testNgc;break;
        case 5:group.rc=-1;break;
        case 6:input.hidden=false;break;
        case 7:input.hidden=false;m.m_macKeepChoice=true;break;
        case 8:input.hidden=false;shared.visible=true;middle.layout=-1;break;
        case 9:input.hidden=false;edit.parent=&other;break;
        case 10:input.hidden=false;input.disabled=true;break;
        case 11:input.hidden=false;input.readOnly=true;break;
        case 12:input.hidden=false;input.masked=false;break;
        case 13:input.error=-1;break;
        case 14:group.pending=true;break;
        case 15:m.m_macKeepChoice=true;break;
        case 16:m.m_macHasNextMethod=false;break;
        case 17:remote=true;break;
        case 18:menu=true;break;
        case 19:alert=true;break;
        case 20:opened=true;break;
        case 21:g_macStatus=true;break;
        case 22:g_macSeguranca=true;break;
        case 23:g_macPedidoLista=true;break;
        case 24:m.m_currentReason=0;break;
        case 25:host.unlock=false;break;
        case 26:list.count=2;break;
        case 27:host.m_activeUserList=nullptr;break;
        case 28:group.signedIn=false;break;
        case 29:group.noPassword=true;break;
        case 30:group.current=&pass;break;
        case 31:m.m_webDialogDismissTrigger=true;break;
        case 32:m.m_requestCredentialsComplete=false;break;
        case 33:m.m_currentViewType=LogonViewManager::LogonView::Status;break;
        case 34:model.state=BioFeedbackState_Authenticated;break;
        case 35:model.detach=true;break;
        case 36:editing=true;break;
        case 37:bio.provider={555};break;
        case 38:pinField.hidden=true;alt.disabled=true;break;
        case 39:pinField.readOnly=true;alt.masked=false;break;
        case 40:group.methods.entries={&bio};break;
        case 41:tile.visible=false;break;
        case 42:input.hidden=false;wrapper.m_isSelectorField=true;break;
        case 43:pin.offered=false;pass.offered=false;break;
        case 44:model.state=Searching;break;
        case 45:input.hidden=false;tile.m_bTileZoomed=false;break;
        case 46:tile.m_dataSourceCredential.p=&pass;input.hidden=false;break;
        }
        host.MacCheckUnlockField();
        assert(!group.writes && !shared.changes);
        for(int tick=0;tick<50;++tick)host.MacCheckUnlockField();
        assert(group.writes==(test<=5 ? 1:0));
        assert(group.current==(test==1?&pin:((test<=4 || test==30)?&pass:&bio)));
        bool repaired=test==6 || test==7;
        assert(shared.changes==int(repaired) && middle.changes==int(repaired));
        assert(!other.changes && !tile.defer);
        assert(group.reads<=2);
        if(test==44){
            model.state=BioFeedbackState_Error;
            assert(BioIdle(model.state));
            m.m_macInputTicks=0;
            host.MacCheckUnlockField();host.MacCheckUnlockField();
            assert(group.writes==1 && group.current==&pass);
        }
        if(test==5){
            m.m_macInputTicks=0;
            host.MacCheckUnlockField();host.MacCheckUnlockField();
            assert(group.writes==1);
        }
    }
    puts("PASS 47 local unlock scenarios, including 50 repeated ticks, provider visibility, Hello, stale ancestry, F6, account changes and pending authentication");
}
