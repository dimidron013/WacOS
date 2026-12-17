// Standalone UI selection tests. No Windows logon service, credentials, or device access.
#include <vector>
#include <cassert>
#include <cstdio>
using HRESULT=int; using BOOLEAN=bool; using UINT=unsigned; using GUID=int;
constexpr int S_OK=0, S_FALSE=1, CLSID_PicturePasswordCredentialProvider=99;
#define FALSE false
#define FAILED(hr) ((hr)<0)
#define RETURN_IF_FAILED(expr) do {int hr=(expr); if(hr<0)return hr;} while(false)
template<class T> struct ComPtr {
    T* p=nullptr;
    T* Get()const{return p;}
    operator bool()const{return p!=nullptr;}
    T* operator->()const{return p;}
    T** operator&(){return &p;}
    template<class V> int As(V** v){*v=p;return p?0:-1;}
};
namespace LCPD {
struct ICredential{int id; int get_ProviderId(int* out){*out=id;return id<0?-1:0;}};
using Credential=ICredential;
}
namespace WFC {
template<typename T> struct IVector {
    std::vector<T> entries;
    int get_Size(UINT* size){*size=(UINT)entries.size();return 0;}
    int IndexOf(T v, UINT* idx, BOOLEAN* ok){*ok=false;for(UINT i=0;i<entries.size();i++)if(entries[i]==v){*idx=i;*ok=true;break;}return 0;}
    int GetAt(UINT i,T* out){if(i>=entries.size())return -1;*out=entries[i];return 0;}
};
template<typename T> using IObservableVector=IVector<T>;
}
namespace LCPD {
struct ICredentialGroup{
    WFC::IVector<Credential*> methods;
    ICredential* current=nullptr;
    bool pending=false;
    int writes=0, result=0;
    int get_SelectedCredential(ICredential** c){*c=current;return 0;}
    int get_IsAutoSubmitPending(BOOLEAN* x){*x=pending;return 0;}
    int get_Credentials(WFC::IObservableVector<Credential*>** x){*x=&methods;return 0;}
    int put_SelectedCredential(ICredential* x){++writes;if(!result)current=x;return result;}
};
}
enum class LogonView {SelectedCredential,UserSelection,Status};
struct LogonViewManager {
    ComPtr<LCPD::ICredentialGroup> m_selectedGroup;
    LogonView m_currentViewType=LogonView::SelectedCredential;
    bool m_webDialogDismissTrigger=false, m_macKeepChoice=false;
    HRESULT MacNextMethod(bool select);
};
#include "method-under-test.inc"
int main(){
    using namespace LCPD;
    ICredential bio{1},pin{2},pass{3},picture{99},bad{-1};
    ICredentialGroup group;
    LogonViewManager m;
    assert(m.MacNextMethod(true)==S_FALSE);
    m.m_selectedGroup.p=&group;
    assert(m.MacNextMethod(true)==S_FALSE);
    group.current=&bio; group.methods.entries={&bio};
    assert(m.MacNextMethod(false)==S_FALSE && m.MacNextMethod(true)==S_FALSE);
    group.methods.entries={&bio,&picture,nullptr,&bad};
    assert(m.MacNextMethod(false)==S_FALSE && m.MacNextMethod(true)==S_FALSE);
    group.methods.entries={&pin,&pass};
    assert(m.MacNextMethod(true)==S_FALSE);
    group.methods.entries={&bio,&picture,&pin,&pass};
    assert(m.MacNextMethod(false)==S_OK && !group.writes && group.current==&bio);
    m.m_currentViewType=LogonView::UserSelection;assert(m.MacNextMethod(true)==S_FALSE);
    m.m_currentViewType=LogonView::Status;assert(m.MacNextMethod(true)==S_FALSE);
    m.m_currentViewType=LogonView::SelectedCredential;
    m.m_webDialogDismissTrigger=true;assert(m.MacNextMethod(true)==S_FALSE);m.m_webDialogDismissTrigger=false;
    group.pending=true; assert(m.MacNextMethod(true)==S_FALSE && group.writes==0); group.pending=false;
    assert(m.MacNextMethod(true)==S_OK && group.current==&pin && m.m_macKeepChoice);
    assert(m.MacNextMethod(true)==S_OK && group.current==&pass);
    assert(m.MacNextMethod(true)==S_OK && group.current==&bio);
    group.result=-1;
    assert(m.MacNextMethod(true)==-1 && group.current==&bio && group.writes==4);
    puts("PASS 14 selection cases");
}
