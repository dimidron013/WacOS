// UI-only replay of account picker callbacks. All data and windows are synthetic.
#include <cassert>
#include <cstdio>
#include <deque>
#include <functional>
using HRESULT=int;
#define FAILED(expr) ((expr)<0)
#define LOG_IF_FAILED(expr) (void)(expr)
namespace LC {constexpr int LogonUIRequestReason_LogonUILogon=0, LogonUIRequestReason_LogonUIUnlock=1;}
using BOOLEAN=bool;
constexpr bool TRUE=true;
struct IUnknown {virtual ~IUnknown()=default;};
namespace LCPD {
enum BioFeedbackState {Idle,Busy};
struct ICredentialGroup:IUnknown{
    bool pending=false;
    HRESULT get_IsAutoSubmitPending(bool* p){*p=pending;return 0;}
};
}
struct IInspectable:LCPD::ICredentialGroup{};
namespace MacInput{bool BioIdle(LCPD::BioFeedbackState state){return state==LCPD::Idle;}}
bool requested=false;
bool MacUnlockListRequested(){return requested;}
template<class T> struct ComPtr{
    T* p=nullptr;
    ComPtr(T* value=nullptr):p(value){}
    T* Get()const{return p;}
    template<class U> int As(U** out)const{*out=dynamic_cast<U*>(p);return *out?0:-1;}
    T** operator&(){return &p;}
    T* operator->()const{return p;}
    explicit operator bool() const{return p!=nullptr;}
};
void MacCompLog(const wchar_t*){}
struct Queue{
    bool reject=false;
    std::deque<std::function<void()>> jobs{};
    void run(){
        int n=0;
        while(!jobs.empty()){assert(++n<=3);auto job=jobs.front();jobs.pop_front();job();}
    }
};
int BeginInvoke(Queue* q,std::function<void()> job){
    if(q->reject)return -1;
    q->jobs.push_back(job);return 0;
}
struct UserList{
    bool ready=false,enabled=false,focused=false;
    IInspectable* zoomed=nullptr;
    void MacListMode(bool mode){ready=mode;}
    void EnableList(){enabled=true;}
    void FindAndSetKeyFocus(){assert(ready&&enabled);focused=true;}
    IInspectable* GetZoomedTile(){return zoomed;}
    int UnzoomList(IInspectable* p){assert(p==zoomed);zoomed=nullptr;MacListMode(true);return 0;}
};
struct CLogonFrame{UserList* m_LogonUserList=nullptr;static CLogonFrame* GetSingleton();};
static CLogonFrame frame;
CLogonFrame* CLogonFrame::GetSingleton(){return &frame;}
bool MacListaAberta(){return frame.m_LogonUserList->ready;}
struct Model{
    IInspectable* current=nullptr;
    bool reject=false,ignore=false;
    int clear=0,pick=0;
    LCPD::BioFeedbackState state=LCPD::Idle;
    HRESULT get_CurrentBioFeedbackState(LCPD::BioFeedbackState* p){*p=state;return 0;}
    std::function<void()> onPick{};
    int get_SelectedUserOrV1Credential(IInspectable** out){*out=current;return 0;}
    int put_SelectedUserOrV1Credential(IInspectable* p){
        if(p)++pick;else ++clear;
        if(reject)return -1;
        if(ignore)return 0;
        current=p;
        if(p && onPick)onPick();
        return 0;
    }
};
struct LogonViewManager{
    enum class LogonView{UserSelection,SelectedCredential,Status};
    LogonView m_currentViewType=LogonView::SelectedCredential;
    int m_currentReason=LC::LogonUIRequestReason_LogonUILogon;
    bool s_macListDone=false,m_requestCredentialsComplete=true,m_webDialogDismissTrigger=false;
    bool m_macBuildingView=false,m_macUnlockRetried=false;
    unsigned m_macListRevision=0;
    ComPtr<Model> m_credProvDataModel;
    ComPtr<Queue> m_Dispatcher;
    int draws=0;
    int ShowCredentialView(bool refresh){
        assert(refresh && m_credProvDataModel->current && m_requestCredentialsComplete);
        ++draws;++m_macListRevision;m_currentViewType=LogonView::SelectedCredential;return 0;
    }
    void MacPresentUserList();
    bool FirstList(ComPtr<IInspectable> selected,unsigned n);
    void MacSelectVisibleTile(IInspectable* item);
    void MacQueueTileSync(IInspectable* item,unsigned revision,bool restoring);
};
#include "switch.inc"
int main(){
    using View=LogonViewManager::LogonView;
    for(int test=0;test<18;test++){
        Queue queue;
        UserList list;
        IInspectable old,other;
        Model model,replacement;
        LogonViewManager manager;
        frame.m_LogonUserList=&list;
        manager.m_Dispatcher=&queue;
        manager.m_credProvDataModel=&model;
        model.current=&old;
        if(test==1)manager.m_currentReason=1;
        if(test==2)manager.s_macListDone=true;
        if(test==3)model.current=nullptr;
        if(test==4)queue.reject=true;
        if(test==5)list.zoomed=&old;
        bool shown=manager.FirstList(model.current,test==0?1:2);
        if(test<4){assert(!shown&&!list.ready&&queue.jobs.empty());continue;}
        assert(shown&&list.ready&&list.enabled&&list.focused&&!list.zoomed);
        assert(manager.m_currentViewType==View::UserSelection);
        if(test==4){assert(queue.jobs.empty());continue;}
        if(test==5){queue.run();assert(model.clear==1&&!model.current&&list.ready);continue;}
        if(test==6){model.reject=true;queue.run();assert(list.ready&&model.current==&old);continue;}
        if(test==7){queue.run();assert(!model.current);}
        if(test==8)model.onPick=[&](){manager.ShowCredentialView(true);};
        if(test==9)model.reject=true;
        if(test==10)model.ignore=true;
        manager.MacSelectVisibleTile(test==11?&old:&other);
        if(test==12)manager.m_requestCredentialsComplete=false;
        if(test==13)manager.m_webDialogDismissTrigger=true;
        if(test==14)manager.m_credProvDataModel=&replacement;
        if(test==15)manager.m_currentViewType=View::Status;
        if(test==16)manager.MacSelectVisibleTile(&old);
        if(test==17)++manager.m_macListRevision;
        queue.run();
        assert(manager.draws==((test==7||test==8||test==11||test==16)?1:0));
        assert(model.clear==(test==7?1:0));
        assert(model.current==((test==9||test==10||test==11||test==16)?&old:&other));
        assert(model.pick==(test==16?2:1));
    }
    for(int test=0;test<11;++test){
        Queue queue;
        UserList list;
        IInspectable old,other;
        Model model;
        LogonViewManager manager;
        frame.m_LogonUserList=&list;
        manager.m_Dispatcher=&queue;
        manager.m_credProvDataModel=&model;
        manager.m_currentReason=LC::LogonUIRequestReason_LogonUIUnlock;
        model.current=&old;
        list.ready=true;
        requested=false;
        if(test!=1)manager.m_currentViewType=View::UserSelection;
        manager.MacQueueTileSync(&old,manager.m_macListRevision,true);
        if(test==2)model.current=&other;
        if(test==3)old.pending=true;
        if(test==4)model.state=LCPD::Busy;
        if(test==5)requested=true;
        if(test==6)manager.m_currentViewType=View::Status;
        if(test==7)list.ready=false;
        if(test==8)manager.m_requestCredentialsComplete=false;
        if(test==9)++manager.m_macListRevision;
        if(test==10)model.current=nullptr;
        queue.run();
        assert(manager.draws==(test<2?1:0));
        assert(!model.pick&&!model.clear);
    }
    puts("PASS 18 picker and 11 unlock sync scenarios, including missing events, stale callbacks, reselect, cancellation, modal and rapid changes");
}
