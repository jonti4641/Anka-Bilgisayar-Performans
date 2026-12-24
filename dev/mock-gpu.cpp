// Sahte sürücü kitaplıkları: AMD ADLX ve NVIDIA NVAPI'nin RESMÎ başlıklarıyla derlenir, böylece Anka'nın kullandığı
// işlev sıraları ve yapı konumları üreticinin tanımlarına karşı sınanır. Uygulamaya dahil edilmez.
//   x86_64-w64-mingw32-g++ -shared -DMOCK_AMD -I<ADLX/SDK/Include> mock-gpu.cpp -o amdadlx64.dll
//   x86_64-w64-mingw32-g++ -shared -DMOCK_NV  -I<nvapi>            mock-gpu.cpp -o nvapi64.dll
#include <windows.h>
#include <map>
// Gerçek sürücü ayarları kalıcı saklar; sahte kitaplık da bellekten atılıp değerlerini unutmasın.
BOOL WINAPI DllMain(HINSTANCE h, DWORD r, LPVOID) { HMODULE m; if (r == DLL_PROCESS_ATTACH) GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_PIN | GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, (LPCWSTR)h, &m); return TRUE; }
#ifdef MOCK_AMD
#include "ADLX.h"
#include "ISystem.h"
#include "I3DSettings1.h"
using namespace adlx;
static int live = 0;
#define REF adlx_long ADLX_STD_CALL Acquire() override { ++live; return ++n; } adlx_long ADLX_STD_CALL Release() override { --live; return --n; } adlx_long n = 1;
#define NOQI ADLX_RESULT ADLX_STD_CALL QueryInterface(const wchar_t*, void**) override { return ADLX_UNKNOWN_INTERFACE; }
#define R ADLX_RESULT ADLX_STD_CALL
#define SUP(v) R IsSupported(adlx_bool* s) override { *s = v; return ADLX_OK; }
#define EN(var) R IsEnabled(adlx_bool* s) override { *s = var; return ADLX_OK; } R SetEnabled(adlx_bool v) override { var = v; return ADLX_OK; }
static bool lag=false, chill=false, frtc=true, es=true, mlaa=false, an=true, mfg=false; static int vs=3, tm=2;
struct Gpu : IADLXGPU { REF NOQI
  R VendorId(const char** v) override{*v="1002";return ADLX_OK;} R ASICFamilyType(ADLX_ASIC_FAMILY_TYPE*) const override{return ADLX_FAIL;} R Type(ADLX_GPU_TYPE*) const override{return ADLX_FAIL;} R IsExternal(adlx_bool*) const override{return ADLX_FAIL;}
  R Name(const char** v) const override{*v="Sahte Radeon";return ADLX_OK;} R DriverPath(const char**) const override{return ADLX_FAIL;} R PNPString(const char**) const override{return ADLX_FAIL;} R HasDesktops(adlx_bool*) const override{return ADLX_FAIL;} R TotalVRAM(adlx_uint*) override{return ADLX_FAIL;} R VRAMType(const char**) override{return ADLX_FAIL;} R BIOSInfo(const char**,const char**,const char**) override{return ADLX_FAIL;} R DeviceId(const char**) override{return ADLX_FAIL;} R RevisionId(const char**) override{return ADLX_FAIL;} R SubSystemId(const char**) override{return ADLX_FAIL;} R SubSystemVendorId(const char**) override{return ADLX_FAIL;} R UniqueId(adlx_int*) override{return ADLX_FAIL;} } gpu;
struct List : IADLXGPUList { REF NOQI
  adlx_uint ADLX_STD_CALL Size() override{return 1;} adlx_bool ADLX_STD_CALL Empty() override{return false;} adlx_uint ADLX_STD_CALL Begin() override{return 0;} adlx_uint ADLX_STD_CALL End() override{return 1;}
  R At(const adlx_uint, IADLXInterface**) override{return ADLX_FAIL;} R Clear() override{return ADLX_FAIL;} R Remove_Back() override{return ADLX_FAIL;} R Add_Back(IADLXInterface*) override{return ADLX_FAIL;}
  R At(const adlx_uint i, IADLXGPU** g) override{if(i)return ADLX_NOT_FOUND;gpu.Acquire();*g=&gpu;return ADLX_OK;} R Add_Back(IADLXGPU*) override{return ADLX_FAIL;} } list;
struct Lag : IADLX3DAntiLag { REF NOQI SUP(true) R IsEnabled(adlx_bool* s) override{*s=lag;return ADLX_OK;} R SetEnabled(adlx_bool v) override{lag=v;if(v)chill=false;return ADLX_OK;} } o1;
struct Chill : IADLX3DChill { REF NOQI SUP(true) EN(chill) R GetFPSRange(ADLX_IntRange*) override{return ADLX_FAIL;} R GetMinFPS(adlx_int* v) override{*v=60;return ADLX_OK;} R GetMaxFPS(adlx_int* v) override{*v=164;return ADLX_OK;} R SetMinFPS(adlx_int) override{return ADLX_FAIL;} R SetMaxFPS(adlx_int) override{return ADLX_FAIL;} } o2;
struct Boost : IADLX3DBoost { REF NOQI SUP(false) R IsEnabled(adlx_bool*) override{return ADLX_NOT_SUPPORTED;} R SetEnabled(adlx_bool) override{return ADLX_NOT_SUPPORTED;} R GetResolutionRange(ADLX_IntRange*) override{return ADLX_FAIL;} R GetResolution(adlx_int*) override{return ADLX_FAIL;} R SetResolution(adlx_int) override{return ADLX_FAIL;} } o3;
struct ES : IADLX3DEnhancedSync { REF NOQI SUP(true) EN(es) } o4;
struct VS : IADLX3DWaitForVerticalRefresh { REF NOQI SUP(true) R IsEnabled(adlx_bool* s) override{*s=vs!=0;return ADLX_OK;} R GetMode(ADLX_WAIT_FOR_VERTICAL_REFRESH_MODE* m) override{*m=(ADLX_WAIT_FOR_VERTICAL_REFRESH_MODE)vs;return ADLX_OK;} R SetMode(ADLX_WAIT_FOR_VERTICAL_REFRESH_MODE m) override{vs=m;return ADLX_OK;} } o5;
struct FR : IADLX3DFrameRateTargetControl { REF NOQI SUP(true) EN(frtc) R GetFPSRange(ADLX_IntRange*) override{return ADLX_FAIL;} R GetFPS(adlx_int* v) override{*v=164;return ADLX_OK;} R SetFPS(adlx_int) override{return ADLX_FAIL;} } o6;
struct ML : IADLX3DMorphologicalAntiAliasing { REF NOQI SUP(true) EN(mlaa) } o7;
struct AN : IADLX3DAnisotropicFiltering { REF NOQI SUP(true) EN(an) R GetLevel(ADLX_ANISOTROPIC_FILTERING_LEVEL*) override{return ADLX_FAIL;} R SetLevel(ADLX_ANISOTROPIC_FILTERING_LEVEL) override{return ADLX_FAIL;} } o8;
struct TS : IADLX3DTessellation { REF NOQI SUP(true) R GetMode(ADLX_TESSELLATION_MODE* m) override{*m=(ADLX_TESSELLATION_MODE)tm;return ADLX_OK;} R GetLevel(ADLX_TESSELLATION_LEVEL*) override{return ADLX_FAIL;} R SetMode(ADLX_TESSELLATION_MODE m) override{tm=m;return ADLX_OK;} R SetLevel(ADLX_TESSELLATION_LEVEL) override{return ADLX_FAIL;} } o9;
struct MF : IADLX3DAMDFluidMotionFrames { REF NOQI SUP(true) EN(mfg) } o10;
#define GET(name,type,obj) R name(IADLXGPU* g, type** p) override { if(g!=&gpu) return ADLX_INVALID_ARGS; obj.Acquire(); *p=&obj; return ADLX_OK; }
struct S3 : IADLX3DSettingsServices1 { REF
  R QueryInterface(const wchar_t* id, void** p) override{ if(wcscmp(id,L"IADLX3DSettingsServices1")) return ADLX_UNKNOWN_INTERFACE; Acquire(); *p=this; return ADLX_OK; }
  GET(GetAntiLag,IADLX3DAntiLag,o1) GET(GetChill,IADLX3DChill,o2) GET(GetBoost,IADLX3DBoost,o3) GET(GetEnhancedSync,IADLX3DEnhancedSync,o4) GET(GetWaitForVerticalRefresh,IADLX3DWaitForVerticalRefresh,o5) GET(GetFrameRateTargetControl,IADLX3DFrameRateTargetControl,o6) GET(GetMorphologicalAntiAliasing,IADLX3DMorphologicalAntiAliasing,o7) GET(GetAnisotropicFiltering,IADLX3DAnisotropicFiltering,o8) GET(GetTessellation,IADLX3DTessellation,o9)
  R GetImageSharpening(IADLXGPU*,IADLX3DImageSharpening**) override{return ADLX_FAIL;} R GetAntiAliasing(IADLXGPU*,IADLX3DAntiAliasing**) override{return ADLX_FAIL;} R GetRadeonSuperResolution(IADLX3DRadeonSuperResolution**) override{return ADLX_FAIL;} R GetResetShaderCache(IADLXGPU*,IADLX3DResetShaderCache**) override{return ADLX_FAIL;} R Get3DSettingsChangedHandling(IADLX3DSettingsChangedHandling**) override{return ADLX_FAIL;}
  R GetAMDFluidMotionFrames(IADLX3DAMDFluidMotionFrames** p) override{o10.Acquire();*p=&o10;return ADLX_OK;} } s3;
struct Sys : IADLXSystem {
  R HybridGraphicsType(ADLX_HG_TYPE*) override{return ADLX_FAIL;} R GetGPUs(IADLXGPUList** p) override{list.Acquire();*p=&list;return ADLX_OK;} R QueryInterface(const wchar_t*,void**) override{return ADLX_FAIL;}
  R GetDisplaysServices(IADLXDisplayServices**) override{return ADLX_FAIL;} R GetDesktopsServices(IADLXDesktopServices**) override{return ADLX_FAIL;} R GetGPUsChangedHandling(IADLXGPUsChangedHandling**) override{return ADLX_FAIL;} R EnableLog(ADLX_LOG_DESTINATION,ADLX_LOG_SEVERITY,IADLXLog*,const wchar_t*) override{return ADLX_FAIL;}
  R Get3DSettingsServices(IADLX3DSettingsServices** p) override{s3.Acquire();*p=&s3;return ADLX_OK;} R GetGPUTuningServices(IADLXGPUTuningServices**) override{return ADLX_FAIL;} R GetPerformanceMonitoringServices(IADLXPerformanceMonitoringServices**) override{return ADLX_FAIL;} R TotalSystemRAM(adlx_uint*) override{return ADLX_FAIL;} R GetI2C(IADLXGPU*,IADLXI2C**) override{return ADLX_FAIL;} } sys_;
extern "C" __declspec(dllexport) ADLX_RESULT ADLXQueryFullVersion(adlx_uint64* v){*v=ADLX_FULL_VERSION;return ADLX_OK;}
extern "C" __declspec(dllexport) ADLX_RESULT ADLXInitialize(adlx_uint64 v, IADLXSystem** s){if(v!=ADLX_FULL_VERSION)return ADLX_BAD_VER;*s=&sys_;return ADLX_OK;}
// Açıkta nesne kaldıysa sürecin tamamını düşür: sızıntı testi sessiz geçmesin.
extern "C" __declspec(dllexport) ADLX_RESULT ADLXTerminate(){if(live!=0)ExitProcess(77);return ADLX_OK;}
#endif
#ifdef MOCK_NV
#include "nvapi.h"
#include "NvApiDriverSettings.h"
static std::map<NvU32,NvU32> val={{FRL_FPS_ID,141},{VSYNCMODE_ID,VSYNCMODE_FORCEON}},saved=val;
static NvAPI_Status zero(){return NVAPI_OK;}
static NvAPI_Status mk(void**p){val=saved;*p=(void*)0x11;return NVAPI_OK;}
static NvAPI_Status one(void*s){return s==(void*)0x11?NVAPI_OK:NVAPI_ERROR;}
static NvAPI_Status base(void*s,void**p){*p=(void*)0x22;return one(s);}
static NvAPI_Status save(void*s){saved=val;return one(s);}
static NvAPI_Status get(void*s,void*p,NvU32 id,NVDRS_SETTING*x){if(p!=(void*)0x22||x->version!=NVDRS_SETTING_VER)return NVAPI_INCOMPATIBLE_STRUCT_VERSION;if(!val.count(id))return NVAPI_SETTING_NOT_FOUND;x->settingId=id;x->settingType=NVDRS_DWORD_TYPE;x->isCurrentPredefined=0;x->u32CurrentValue=val[id];return one(s);}
static NvAPI_Status set(void*s,void*p,NVDRS_SETTING*x){if(p!=(void*)0x22||x->version!=NVDRS_SETTING_VER||x->settingType!=NVDRS_DWORD_TYPE)return NVAPI_INCOMPATIBLE_STRUCT_VERSION;val[x->settingId]=x->u32CurrentValue;return one(s);}
static NvAPI_Status def(void*s,void*,NvU32 id){val.erase(id);return one(s);}
extern "C" __declspec(dllexport) void* nvapi_QueryInterface(NvU32 id){switch(id){case 0x0150e828:case 0xd22bdd7e:return(void*)zero;case 0x0694d52e:return(void*)mk;case 0xdad9cff8:case 0x375dbd6b:return(void*)one;case 0xda8466a0:return(void*)base;case 0xfcbc7e14:return(void*)save;case 0x73bf8338:return(void*)get;case 0x577dd202:return(void*)set;case 0x53f0381e:return(void*)def;}return 0;}
#endif
