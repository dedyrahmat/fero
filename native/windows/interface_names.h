#pragma once

#include <winsock2.h>
#include <windows.h>
#include <iphlpapi.h>
#include <map>
#include <string>
#include <utility>
#include <vector>

namespace fero {

inline std::string interface_name_utf8(wchar_t const* wide_name) {
    if (!wide_name) return {};
    int const count = WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, wide_name,
        -1, nullptr, 0, nullptr, nullptr);
    if (count <= 1) return {};
    std::string name(count, '\0');
    if (WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, wide_name,
        -1, name.data(), count, nullptr, nullptr) != count) return {};
    name.pop_back();
    return name;
}

inline std::map<std::string, std::string> windows_interface_names() {
    // Keep the routing GUID and decode FriendlyName independently of the process locale.
    ULONG size = 16384;
    std::vector<unsigned char> buffer(size);
    IP_ADAPTER_ADDRESSES* addresses = nullptr;
    ULONG result = ERROR_BUFFER_OVERFLOW;
    for (int tries = 0; tries < 3 && result == ERROR_BUFFER_OVERFLOW; ++tries) {
        buffer.resize(size);
        addresses = reinterpret_cast<IP_ADAPTER_ADDRESSES*>(buffer.data());
        result = GetAdaptersAddresses(AF_UNSPEC,
            GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER,
            nullptr, addresses, &size);
    }
    std::map<std::string, std::string> names;
    if (result != NO_ERROR) return names;
    for (auto const* adapter = addresses; adapter; adapter = adapter->Next) {
        auto name = interface_name_utf8(adapter->FriendlyName);
        if (!name.empty() && adapter->AdapterName) {
            names.emplace(adapter->AdapterName, std::move(name));
        }
    }
    return names;
}

}
