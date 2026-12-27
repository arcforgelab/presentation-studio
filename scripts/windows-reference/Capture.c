// Standalone Windows helper. It does not connect to a network or run at login.
// Only explicit hotkeys capture visible pixels inside ProPresenter's main window.
#define UNICODE 1
#define _UNICODE 1
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <objidl.h>
#include <shellapi.h>
#include <gdiplus.h>
#include <shlwapi.h>
#include <dwmapi.h>
#ifndef CAPTUREBLT
#define CAPTUREBLT 0x40000000
#endif
#ifndef MOD_NOREPEAT
#define MOD_NOREPEAT 0x4000
#endif

static WCHAR folder[MAX_PATH], path[MAX_PATH], statusText[256], title[80];
static HWND statusLine;
static unsigned count,errorStage;
static ULONG_PTR token;
static const CLSID png = {0x557cf406,0x1a04,0x11d3,{0x9a,0x73,0,0,0xf8,0x1e,0xf3,0x2e}};
static void status(const WCHAR *text){
    SetWindowTextW(statusLine,text);
}
static BOOL isPresenter(HWND window){
    DWORD pid=0,length=MAX_PATH;
    WCHAR name[MAX_PATH];
    GetWindowThreadProcessId(window,&pid);
    HANDLE process=OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION,FALSE,pid);
    if (!process) return FALSE;
    BOOL ok=QueryFullProcessImageNameW(process,0,name,&length);
    CloseHandle(process);
    return ok && lstrcmpiW(PathFindFileNameW(name),L"ProPresenter.exe")==0;
}
static BOOL writeCapture(HWND target, RECT area){
    int w=area.right-area.left,h=area.bottom-area.top;
    if(w<50||h<50||w>10000||h>10000||(long long)w*h>50000000) return FALSE;
    errorStage=11;
    HDC screen=GetDC(NULL);
    if(!screen) return FALSE;
    HDC copy=CreateCompatibleDC(screen);
    HBITMAP bitmap=CreateCompatibleBitmap(screen,w,h);
    HGDIOBJ previous=copy && bitmap ? SelectObject(copy,bitmap):NULL;
    BOOL ok=previous && BitBlt(copy,0,0,w,h,screen,area.left,area.top,SRCCOPY|CAPTUREBLT);
    if (!ok && previous) {
        HDC own=GetWindowDC(target);
        if(own) {
            RECT full;
            if(GetWindowRect(target,&full))
                ok=BitBlt(copy,0,0,w,h,own,area.left-full.left,area.top-full.top,SRCCOPY);
            ReleaseDC(target,own);
        }
    }
    errorStage=ok ? 12 : 13;
    if(previous) SelectObject(copy,previous);
    if(copy) DeleteDC(copy);
    ReleaseDC(NULL,screen);
    GpBitmap *image=NULL;
    if(ok && target==GetForegroundWindow() && GdipCreateBitmapFromHBITMAP(bitmap,NULL,&image)==Ok){
        WCHAR file[90];SYSTEMTIME tm;GetLocalTime(&tm);
        wsprintfW(file,L"%03u-%02u%02u%02u-%ux%u-%udpi.png",count+1,(unsigned)tm.wHour,
            (unsigned)tm.wMinute,(unsigned)tm.wSecond,w,h,GetDpiForWindow(target));
        errorStage=14;
        ok=PathCombineW(path,folder,file)!=NULL && GetFileAttributesW(path)==INVALID_FILE_ATTRIBUTES;
        if(ok) {
            GpStatus result=GdipSaveImageToFile((GpImage*)image,path,&png,NULL);
            errorStage=20+(unsigned)result;
            ok=result==Ok;
        }
        GdipDisposeImage((GpImage*)image);
    }else ok=FALSE;
    if(bitmap) DeleteObject(bitmap);
    return ok;
}
static void capture(void){
    HWND active=GetForegroundWindow();
    if(!active||!isPresenter(active)||IsIconic(active)){
        status(L"Сначала откройте окно ProPresenter.");
        MessageBeep(MB_ICONWARNING);return;
    }
    RECT area;
    if(FAILED(DwmGetWindowAttribute(active,DWMWA_EXTENDED_FRAME_BOUNDS,&area,sizeof area))
        && !GetWindowRect(active,&area)){status(L"Не удалось определить границы окна.");return;}
    RECT desktop={GetSystemMetrics(SM_XVIRTUALSCREEN),GetSystemMetrics(SM_YVIRTUALSCREEN),0,0};
    desktop.right=desktop.left+GetSystemMetrics(SM_CXVIRTUALSCREEN);
    desktop.bottom=desktop.top+GetSystemMetrics(SM_CYVIRTUALSCREEN);
    if(!IntersectRect(&area,&area,&desktop)||!writeCapture(active,area)){
        status(L"Ошибка сохранения PNG. Проверьте доступ к папке и фокус окна.");
        MessageBeep(MB_ICONWARNING);return;
    }
    ++count;
    wsprintfW(statusText,L"Сохранено снимков — %u. Для следующего нажмите Ctrl + Alt + F8.",count);
    status(statusText);
}
static LRESULT CALLBACK handler(HWND window,UINT message,WPARAM w,LPARAM l){
    switch(message){
        case WM_HOTKEY:
            if(w==1 || w==3) capture();
            if(w==2) ShowWindow(window,SW_RESTORE);
            return 0;
        case WM_COMMAND:
            if(LOWORD(w)==1) ShowWindow(window,SW_MINIMIZE);
            if(LOWORD(w)==2) ShellExecuteW(window,L"open",folder,NULL,NULL,SW_SHOWNORMAL);
            if(LOWORD(w)==3) DestroyWindow(window);
            return 0;
        case WM_DESTROY:
            UnregisterHotKey(window,1);UnregisterHotKey(window,2);UnregisterHotKey(window,3);PostQuitMessage(0);return 0;
    }
    return DefWindowProcW(window,message,w,l);
}
static HWND control(HWND parent, LPCWSTR klass,LPCWSTR text,DWORD style,int x,int y,int w,int h,int id){
    HWND child=CreateWindowExW(0,klass,text,WS_CHILD|WS_VISIBLE|style,x,y,w,h,parent,(HMENU)(UINT_PTR)id,NULL,NULL);
    SendMessageW(child,WM_SETFONT,(WPARAM)GetStockObject(DEFAULT_GUI_FONT),TRUE);
    return child;
}
void WINAPI entry(void){
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    HINSTANCE module=GetModuleHandleW(NULL);
    WNDCLASSW klass={0};
    klass.lpfnWndProc=handler;klass.hInstance=module;
    klass.hbrBackground=(HBRUSH)(COLOR_WINDOW+1);klass.hCursor=LoadCursorW(NULL,IDC_ARROW);
    klass.lpszClassName=L"PresentationStudioCapture";
    struct GdiplusStartupInput input={1,NULL,FALSE,TRUE};
    if(!RegisterClassW(&klass)||GdiplusStartup(&token,&input,NULL)!=Ok) ExitProcess(1);
    SYSTEMTIME tm; GetLocalTime(&tm);
    wsprintfW(title,L"ProPresenter-%04u%02u%02u-%02u%02u%02u",(unsigned)tm.wYear,(unsigned)tm.wMonth,
        (unsigned)tm.wDay,(unsigned)tm.wHour,(unsigned)tm.wMinute,(unsigned)tm.wSecond);
    if (!GetModuleFileNameW(NULL,path,MAX_PATH) || !PathRemoveFileSpecW(path) ||
        !PathCombineW(folder,path,title) || !CreateDirectoryW(folder,NULL)){
        MessageBoxW(NULL,L"Нет доступа для записи рядом с программой. Скопируйте её в отдельную папку и повторите запуск.",
                    L"Снимки ProPresenter",MB_OK|MB_ICONWARNING);ExitProcess(2);
    }
    HWND window=CreateWindowExW(0,klass.lpszClassName,L"Снимки интерфейса ProPresenter",
        WS_OVERLAPPED|WS_SYSMENU|WS_CAPTION|WS_MINIMIZEBOX,CW_USEDEFAULT,CW_USEDEFAULT,570,316,NULL,NULL,module,NULL);
    if(!window) ExitProcess(3);
    control(window,L"STATIC",L"1. Сверните это окно и разверните ProPresenter.\n2. Откройте нужное меню, подменю или редактор.\n3. Нажмите Ctrl + Alt + F8 для каждого снимка. Ctrl + Alt + F9 вернёт это окно.",0,18,18,528,60,0);
    control(window,L"STATIC",L"PNG сохраняются только по нажатию клавиш. В кадр попадёт всё видимое внутри границ активного окна ProPresenter. Закройте уведомления и личные данные.",0,18,82,519,40,0);
    control(window,L"STATIC",folder,SS_PATHELLIPSIS|SS_NOPREFIX,18,136,519,22,0);
    statusLine=control(window,L"STATIC",L"Клавиши готовы. Снимки сохраняются рядом с программой.",0,18,169,522,38,0);
    control(window,L"BUTTON",L"Свернуть",BS_DEFPUSHBUTTON|WS_TABSTOP,18,222,133,30,1);
    control(window,L"BUTTON",L"Открыть папку",BS_PUSHBUTTON|WS_TABSTOP,159,222,192,30,2);
    control(window,L"BUTTON",L"Завершить",BS_PUSHBUTTON|WS_TABSTOP,361,222,168,30,3);
    if(lstrcmpW(GetCommandLineW(),L"--self-test")==0 || StrStrW(GetCommandLineW(),L" --self-test")!=NULL) {
        // Only for the isolated graphical fixture. Never captures another window.
        ShowWindow(window,SW_SHOWNORMAL);
        UpdateWindow(window);
        SetForegroundWindow(window);
        DWORD end=GetTickCount()+1300;
        while((LONG)(end-GetTickCount())>0){
            MSG evt;
            while(PeekMessageW(&evt,NULL,0,0,PM_REMOVE)){TranslateMessage(&evt);DispatchMessageW(&evt);}
            Sleep(10);
        }
        RECT own;
        if (GetForegroundWindow()!=window) ExitProcess(5);
        if (isPresenter(window)) ExitProcess(6);
        if (!GetWindowRect(window,&own)) ExitProcess(7);
        BOOL success=writeCapture(window,own);
        DestroyWindow(window);
        GdiplusShutdown(token);
        ExitProcess(success ? 0 : (errorStage?errorStage:4));
    }
    if(!RegisterHotKey(window,1,MOD_CONTROL|MOD_ALT|MOD_NOREPEAT,VK_F8)){
        MessageBoxW(window,L"Ctrl + Alt + F8 уже занято. Завершите второй экземпляр утилиты.",L"Снимки ProPresenter",MB_OK|MB_ICONWARNING);
        DestroyWindow(window);
    }else{
        RegisterHotKey(window,3,MOD_CONTROL|MOD_SHIFT|MOD_NOREPEAT,VK_F8);
        RegisterHotKey(window,2,MOD_CONTROL|MOD_ALT|MOD_NOREPEAT,VK_F9);
        ShowWindow(window,SW_SHOWNORMAL);UpdateWindow(window);
    }
    MSG message;
    while(GetMessageW(&message,NULL,0,0)>0){
        if(!IsDialogMessageW(window,&message)){TranslateMessage(&message);DispatchMessageW(&message);}
    }
    GdiplusShutdown(token);ExitProcess(0);
}
