#include "macfield.h"
#include <cassert>
#include <cstdio>
#include <initializer_list>
struct Layer {
    float alpha=1;
    float Opacity() const { return alpha; }
};
struct Scene {
    bool ok=true,visible=true,revealed=true,pillPainted=false;
    RECT pillRc{};
    Layer block{},pill{},black{0};
} g;
struct FakeEdit {
    bool live=true,allow=true;
    int calls=0,alpha=255;
};
struct Edit { FakeEdit* hwnd; bool masked,covered; };
FakeEdit a,b,c;
Edit g_macEdits[]={{&a,true,false},{&b,true,false},{&c,false,false}};
static bool valid(FakeEdit* h){return h && h->live;}
static bool setAlpha(FakeEdit* h,int color,int alpha,int flag){
    assert(valid(h) && color==0 && flag==LWA_ALPHA);
    ++h->calls;
    if(h->allow)h->alpha=alpha;
    return h->allow;
}
#define HWND FakeEdit*
#define IsWindow valid
#define SetLayeredWindowAttributes setAlpha
#include "recovery.inc"
#undef SetLayeredWindowAttributes
#undef IsWindow
#undef HWND
int main(){
    const RECT target = MacField::Bounds(2880,1800,2);
    g.pillRc=target;
    assert(!MacCompFieldReady(target));
    MacSyncNativeEdit(&a,MacCompFieldReady(target));
    assert(a.alpha==255 && a.calls==0);
    g.pillPainted=true;
    assert(MacCompFieldReady(target));
    assert(!MacCompFieldReady(RECT{}) && !MacCompFieldReady(MacField::Bounds(1920,1080,1)));
    MacSyncNativeEdit(&a,true);
    MacSyncNativeEdit(&a,true);
    assert(a.alpha==0 && a.calls==1 && !b.calls && !c.calls);
    MacSyncNativeEdit(&b,true);
    assert(a.alpha==255 && b.alpha==0);
    MacSyncNativeEdit(nullptr,false);
    assert(b.alpha==255);
    for(auto gate:{&g.ok,&g.visible,&g.revealed,&g.pillPainted}){
        *gate=false;
        assert(!MacCompFieldReady(target));
        *gate=true;
    }
    for(auto layer:{&g.block,&g.pill}){
        layer->alpha=0;
        assert(!MacCompFieldReady(target));
        layer->alpha=1;
    }
    g.black.alpha=1;assert(!MacCompFieldReady(target));
    b.allow=false;
    MacSyncNativeEdit(&b,true);
    assert(!g_macEdits[1].covered);
    b.allow=true;
    MacSyncNativeEdit(&b,true);
    assert(g_macEdits[1].covered);
    b.live=false;
    MacSyncNativeEdit(&c,true);
    assert(!c.calls);
    int cases=0;
    for(int origin:{-1800,0,1800})for(int h:{600,720,768,900,1080,1800})for(float scale:{1.f,1.25f,1.5f,2.f,2.5f}){
        const RECT frame{0,origin,2880,origin+h};
        const int base=MacField::NativeTop(h,scale,int(700*scale));
        for(int overflow:{0,1,7,48,128,250}){
            RECT pos{1200,origin+h+overflow-60,1552,origin+h+overflow};
            int top=MacField::FitNativeTop(base,base,frame,pos,true);
            assert(top>=0 && top<=base && top==(std::max)(base-overflow,0));
            OffsetRect(&pos,0,top-base);
            assert(top==0 || pos.bottom<=frame.bottom);
            assert(MacField::FitNativeTop(base,top,frame,pos,false)==top);
            ++cases;
        }
    }
    printf("PASS render readiness, masked fallback, method change, failed alpha and %d native positions\n",cases);
}
