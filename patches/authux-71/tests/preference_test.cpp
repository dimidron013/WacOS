#include <cassert>
#include <cstdio>
using HRESULT=int;
using BOOLEAN=unsigned char;
constexpr HRESULT S_OK=0;
constexpr int FALSE=0,TRUE=1,SM_REMOTESESSION=0x1000;
namespace LC {constexpr int LogonUIRequestReason_LogonUIUnlock=1;}
static int remote=0;
int GetSystemMetrics(int index){assert(index==SM_REMOTESESSION);return remote;}
struct DefaultSelector {int m_reason;HRESULT get_UseLastLoggedOnProvider(BOOLEAN* value);};
#include "preference.inc"
int main(){
    for(int r=0;r<=1;++r)for(int reason=0;reason<=5;++reason){
        remote=r;
        DefaultSelector s{reason};
        BOOLEAN last=2;
        assert(s.get_UseLastLoggedOnProvider(&last)==S_OK);
        assert(last==((r==0 && reason==1)?FALSE:TRUE));
    }
    puts("PASS 12 selector cases: only local unlock prefers configured providers over last-used");
}
