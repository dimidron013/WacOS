#include "macfield.h"
#include <cassert>
#include <cstdio>
#include <cwchar>
#include <wrl/client.h>
using Microsoft::WRL::ComPtr;

static constexpr const wchar_t* labels[] = {
L"Digite o PIN",
L"Enter PIN",
L"PIN eingeben",
L"Introduce el PIN",
L"Saisir le code PIN",
L"Inserisci il PIN",
L"PINを入力",
L"PIN 입력",
L"Wprowadź PIN",
L"Введите PIN-код",
L"PIN'i girin",
L"Nhập mã PIN",
L"输入 PIN",
L"Digite a Senha",
L"Enter Password",
L"Passwort eingeben",
L"Introduce la contraseña",
L"Saisir le mot de passe",
L"Inserisci la password",
L"パスワードを入力",
L"암호 입력",
L"Wprowadź hasło",
L"Введите пароль",
L"Parolayı girin",
L"Nhập mật khẩu",
L"输入密码"
};

int main()
{
    ComPtr<IDWriteFactory> factory;
    assert(SUCCEEDED(DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED, __uuidof(IDWriteFactory),
        reinterpret_cast<IUnknown**>(factory.GetAddressOf()))));
    int boxes = 0, masks = 0, texts = 0;
    for (auto screen : { SIZE{1280,720}, SIZE{1366,768}, SIZE{1440,900}, SIZE{1920,1080},
                         SIZE{2560,1440}, SIZE{2880,1800}, SIZE{3840,2160}, SIZE{1080,1920},
                         SIZE{800,600}, SIZE{640,480} })
    for (float d : {1.f,1.25f,1.5f,1.75f,2.f,2.25f,2.5f,3.f})
    {
        const RECT r = MacField::Bounds(screen.cx, screen.cy, d);
        assert(!IsRectEmpty(&r));
        assert(r.left >= 16*d && r.right+16*d <= screen.cx);
        assert(r.top >= 0 && r.bottom+55*d <= screen.cy);
        assert(abs(r.left + r.right - screen.cx) <= 1);
        int original = int(700*d);
        int padding = MacField::NativeTop(screen.cy, d, original);
        assert(padding >= 0 && padding <= original);
        assert(screen.cy-padding >= (std::min)(int(screen.cy),int(200*d)));
        if (screen.cy >= 900*d) assert(padding == original);
        ++boxes;
        float w = float(r.right-r.left);
        if (screen.cx == 2880 && d == 2)
            printf("2880x1800 200%%: (%ld,%ld)..(%ld,%ld), mask capacity %d\n",
                r.left, r.top, r.right, r.bottom, MacField::VisibleMask(127,w,d).count);
        for (int n : {0,1,6,9,10,11,12,13,14,15,16,17,50,127,255,10000})
        {
            auto m = MacField::VisibleMask(n,w,d);
            assert(m.count <= n && (m.count > 0) == (n > 0));
            assert(m.caret >= 14*d && m.caret+1.6f*d <= w-34*d);
            if (n) assert((18+11*(m.count-1)+3.2f)*d < m.caret);
            ++masks;
        }
        for (bool fallback : {true,false})
        for (auto label : labels)
        {
            ComPtr<IDWriteTextFormat> format;
            float size = (fallback ? 12.f : 12.5f)*d;
            float available = w-(fallback ? 48.f : 32.f)*d;
            assert(SUCCEEDED(factory->CreateTextFormat(L"SF Pro Text",nullptr,
                fallback ? DWRITE_FONT_WEIGHT_MEDIUM : DWRITE_FONT_WEIGHT_REGULAR,
                DWRITE_FONT_STYLE_NORMAL,DWRITE_FONT_STRETCH_NORMAL,size,L"ru-RU",&format)));
            format->SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            format->SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
            ComPtr<IDWriteTextLayout> layout;
            assert(SUCCEEDED(factory->CreateTextLayout(label, (UINT32)wcslen(label),format.Get(),200*d,4000,&layout)));
            MacField::FitHint(layout.Get(),available,size);
            DWRITE_TEXT_METRICS tm{};
            assert(SUCCEEDED(layout->GetMetrics(&tm)));
            assert(tm.width > 0 && tm.width <= available+0.5f && tm.lineCount == 1 && tm.height < r.bottom-r.top);
            ++texts;
        }
    }
    auto before = MacField::Bounds(3840,2160,2);
    auto after = MacField::Bounds(1366,768,1.25f);
    assert(before.top > 768 && after.bottom < 768 && after.right < 1366);
    auto dpi = MacField::Bounds(1366,768,1.75f);
    assert(dpi.left < after.left && dpi.bottom <= after.bottom);
    auto empty = MacField::Bounds(0,0,1);
    assert(IsRectEmpty(&empty));
    // Original code at 200%: 16 characters push the caret beyond the 310 px surface.
    assert((18 + 16*11 - 4)*2 > 155*2);
    printf("PASS %d layouts, %d masks, %d DirectWrite labels, resize and DPI changes\n", boxes,masks,texts);
}
