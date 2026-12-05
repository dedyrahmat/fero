#include "../native/windows/interface_names.h"
#include <cassert>
#include <iostream>

int main() {
    assert(fero::interface_name_utf8(L"Wi-Fi \u6d4b\u8bd5") == u8"Wi-Fi \u6d4b\u8bd5");
    auto const names = fero::windows_interface_names();
    assert(!names.empty());
    for (auto const& [id, name] : names) {
        assert(id.size() == 38 && id.front() == '{' && id.back() == '}');
        assert(MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, name.c_str(), -1, nullptr, 0) > 1);
        assert(name != id);
        std::cout << name << '\n';
    }
}
