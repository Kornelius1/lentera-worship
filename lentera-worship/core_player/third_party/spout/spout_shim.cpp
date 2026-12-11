#include <windows.h>
#include <cstdint>
#include <string>
#include "SpoutLibrary.h"

typedef SPOUTLIBRARY* (*GetSpoutFn)();

static GetSpoutFn load_get_spout() {
    static bool tried = false;
    static GetSpoutFn fn = nullptr;
    if (tried) return fn;
    tried = true;

    char path[MAX_PATH] = {0};
    GetModuleFileNameA(nullptr, path, MAX_PATH);
    std::string dir(path);
    size_t pos = dir.find_last_of("\\/");
    if (pos != std::string::npos) {
        dir = dir.substr(0, pos + 1);
    }
    std::string dll_path = dir + "SpoutLibrary.dll";

    HMODULE mod = LoadLibraryA(dll_path.c_str());
    if (!mod) {
        mod = LoadLibraryA("SpoutLibrary.dll");
    }
    if (!mod) {
        return nullptr;
    }
    fn = reinterpret_cast<GetSpoutFn>(GetProcAddress(mod, "GetSpout"));
    return fn;
}

extern "C" void* spout_create(const char* name) {
    auto fn = load_get_spout();
    if (!fn) return nullptr;
    SPOUTLIBRARY* sender = fn();
    if (!sender) return nullptr;

    static bool gl_ready = false;
    if (!gl_ready) {
        gl_ready = sender->CreateOpenGL();
    }

    sender->SetSenderName(name);
    return sender;
}

extern "C" int32_t spout_send(void* handle, const uint8_t* data, uint32_t w, uint32_t h) {
    if (!handle || !data) return 0;
    auto* sender = static_cast<SPOUTLIBRARY*>(handle);
    return sender->SendImage(data, w, h, 0x80E1, false) ? 1 : 0;
}

extern "C" void spout_destroy(void* handle) {
    if (!handle) return;
    auto* sender = static_cast<SPOUTLIBRARY*>(handle);
    sender->ReleaseSender();
    sender->Release();
}
