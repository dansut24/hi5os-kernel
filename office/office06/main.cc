#include "include/cef_app.h"
#include "include/cef_client.h"
#include "include/cef_drag_handler.h"
#include "include/cef_request_handler.h"
#include "include/cef_scheme.h"
#include "include/cef_stream.h"
#include "include/wrapper/cef_stream_resource_handler.h"
#include "include/views/cef_browser_view.h"
#include "include/views/cef_window.h"
#include "include/views/cef_fill_layout.h"
#include "include/cef_display_handler.h"
#include <filesystem>
#include <pwd.h>
#include <sys/stat.h>
#include <cstdio>
#include <cstring>
#include <unistd.h>
namespace {
#include "page.h"
constexpr char kURL[]="hi5office://workspace/";
class HtmlResponse final : public CefStreamResourceHandler {
 public:
 HtmlResponse(CefResponse::HeaderMap headers):CefStreamResourceHandler(200,"OK","text/html",headers,CefStreamReader::CreateForData(const_cast<char*>(kPage),std::strlen(kPage))){}
 void GetResponseHeaders(CefRefPtr<CefResponse> response,int64_t& length,CefString& redirect) override {
  CefStreamResourceHandler::GetResponseHeaders(response,length,redirect);
  response->SetMimeType("text/html");response->SetCharset("utf-8");length=std::strlen(kPage);
 }
 private: IMPLEMENT_REFCOUNTING(HtmlResponse);
};
class Scheme final : public CefSchemeHandlerFactory {
 public:
 CefRefPtr<CefResourceHandler> Create(CefRefPtr<CefBrowser>,CefRefPtr<CefFrame>,const CefString&,CefRefPtr<CefRequest> r) override {
  if(r->GetURL()!=kURL || r->GetMethod()!="GET") return nullptr;
  CefResponse::HeaderMap headers;
  headers.emplace("Content-Security-Policy","default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'");
  headers.emplace("X-Content-Type-Options","nosniff");
  headers.emplace("Cache-Control","no-store");
  return new HtmlResponse(headers);
 }
 private: IMPLEMENT_REFCOUNTING(Scheme);
};
CefRefPtr<CefWindow> Window(CefRefPtr<CefBrowser> b){auto v=CefBrowserView::GetForBrowser(b);return v?v->GetWindow():nullptr;}
class Client final : public CefClient,public CefRequestHandler,public CefDragHandler,public CefDisplayHandler {
 public:
 CefRefPtr<CefRequestHandler> GetRequestHandler() override {return this;}
 CefRefPtr<CefDisplayHandler> GetDisplayHandler() override {return this;}
 void OnTitleChange(CefRefPtr<CefBrowser> browser,const CefString& title) override {
  if(browser->GetMainFrame()->GetURL()!=kURL)return;
  if(title.ToString()=="Hi5Office — Ready")std::fprintf(stderr,"HI5OFFICE_RENDER_READY\n");
  if(title.ToString()=="Hi5Office — Saved")std::fprintf(stderr,"HI5OFFICE_LOCAL_SAVE_PASS\n");
  if(title.ToString()=="Hi5Office — Restored")std::fprintf(stderr,"HI5OFFICE_LOCAL_RESTORE_PASS\n");
 }
 CefRefPtr<CefDragHandler> GetDragHandler() override {return this;}
 bool OnBeforeBrowse(CefRefPtr<CefBrowser> browser,CefRefPtr<CefFrame> frame,CefRefPtr<CefRequest> req,bool gesture,bool) override {
  auto u=req->GetURL().ToString();
  if(u==kURL)return false;
  if(frame->IsMain()&&frame->GetURL()==kURL&&gesture&&req->GetMethod()=="GET"){
   auto w=Window(browser);
   if(w){
    if(u=="hi5office://workspace/window/minimize")w->Minimize();
    else if(u=="hi5office://workspace/window/maximize"){if(w->IsMaximized())w->Restore();else w->Maximize();}
    else if(u=="hi5office://workspace/window/close")w->Close();
   }
  }
  return true;
 }
 void OnDraggableRegionsChanged(CefRefPtr<CefBrowser> browser,CefRefPtr<CefFrame> frame,const std::vector<CefDraggableRegion>& regions) override {
  if(frame->IsMain()&&frame->GetURL()==kURL)if(auto w=Window(browser))w->SetDraggableRegions(regions);
 }
 private:IMPLEMENT_REFCOUNTING(Client);
};
class ViewDelegate final : public CefBrowserViewDelegate {
 public: cef_runtime_style_t GetBrowserRuntimeStyle() override{return CEF_RUNTIME_STYLE_ALLOY;}
 private:IMPLEMENT_REFCOUNTING(ViewDelegate);
};
class WinDelegate final : public CefWindowDelegate {
 public:
 explicit WinDelegate(CefRefPtr<CefBrowserView> view):view_(view){}
 cef_runtime_style_t GetWindowRuntimeStyle() override{return CEF_RUNTIME_STYLE_ALLOY;}
 bool IsFrameless(CefRefPtr<CefWindow>) override{return true;}
 bool CanResize(CefRefPtr<CefWindow>) override{return true;}
 void OnWindowCreated(CefRefPtr<CefWindow> w) override{
  w->SetTitle("Hi5Office");w->SetToFillLayout();w->AddChildView(view_);w->CenterWindow(CefSize(1600,960));w->Show();w->Activate();view_->RequestFocus();
  std::fprintf(stderr,"HI5OFFICE_CEF_FRAME_READY\n");
 }
 bool CanClose(CefRefPtr<CefWindow>) override{auto b=view_?view_->GetBrowser():nullptr;return !b||b->GetHost()->TryCloseBrowser();}
 void OnWindowDestroyed(CefRefPtr<CefWindow>) override{view_=nullptr;CefQuitMessageLoop();}
 private:CefRefPtr<CefBrowserView> view_;IMPLEMENT_REFCOUNTING(WinDelegate);
};
class App final : public CefApp,public CefBrowserProcessHandler {
 public:
 void OnRegisterCustomSchemes(CefRawPtr<CefSchemeRegistrar> r) override{r->AddCustomScheme("hi5office",CEF_SCHEME_OPTION_STANDARD|CEF_SCHEME_OPTION_SECURE|CEF_SCHEME_OPTION_DISPLAY_ISOLATED);}
 CefRefPtr<CefBrowserProcessHandler> GetBrowserProcessHandler() override{return this;}
 void OnBeforeCommandLineProcessing(const CefString&,CefRefPtr<CefCommandLine> c) override{c->AppendSwitch("disable-gpu");c->AppendSwitchWithValue("ozone-platform","x11");}
 void OnContextInitialized() override{
  if(!CefRegisterSchemeHandlerFactory("hi5office","workspace",new Scheme())){CefQuitMessageLoop();return;}
  CefBrowserSettings settings;auto view=CefBrowserView::CreateBrowserView(new Client(),kURL,settings,nullptr,nullptr,new ViewDelegate());CefWindow::CreateTopLevelWindow(new WinDelegate(view));
 }
 private:IMPLEMENT_REFCOUNTING(App);
};
}
int main(int argc,char**argv){
 if(getuid()==0){std::fprintf(stderr,"Hi5Office must not run as root\n");return 1;}
 CefMainArgs args(argc,argv);CefRefPtr<App> app(new App());int code=CefExecuteProcess(args,app,nullptr);if(code>=0)return code;
 // Private, per-user persistent CEF profile; no privileged filesystem bridge.
 const auto* pw=getpwuid(getuid());if(!pw||!pw->pw_dir||pw->pw_dir[0]!='/')return 1;
 std::filesystem::path profile=std::filesystem::path(pw->pw_dir)/".local/share/hi5office/cef";
 std::error_code ec;umask(0077);std::filesystem::create_directories(profile,ec);if(ec||std::filesystem::is_symlink(profile,ec)||ec)return 1;std::filesystem::permissions(profile,std::filesystem::perms::owner_all,std::filesystem::perm_options::replace,ec);if(ec)return 1;
 CefSettings settings;CefString(&settings.root_cache_path)=profile.string();CefString(&settings.cache_path)=profile.string();settings.no_sandbox=false;settings.command_line_args_disabled=true;
 CefString(&settings.resources_dir_path)="/opt/hi5cef";CefString(&settings.locales_dir_path)="/opt/hi5cef/locales";
 if(!CefInitialize(args,settings,app,nullptr))return CefGetExitCode();
 CefRunMessageLoop();CefShutdown();return 0;
}
