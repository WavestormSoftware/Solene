#pragma once

#include <cstdint>
#include <sys/types.h>
#include <vector>

namespace solene {

struct HelperProcess {
    pid_t pid { 0 };
    uint64_t start_time { 0 };
};

// The helpers LibWebView tracks. Call it while the Application is alive.
std::vector<HelperProcess> collect_helper_processes();

// Waits a short, bounded time for the given and every other remaining helper, then ends them.
void reap_helper_processes(std::vector<HelperProcess> helpers);

}
