#include "helper_processes.h"

#ifdef _WIN32

#    include <AK/Windows.h>

// LibCore puts every child in a job that ends with this process (LibCore/ProcessWindows.cpp), and Windows has no zygote.
namespace solene {

std::vector<HelperProcess> collect_helper_processes() { return {}; }

void reap_helper_processes(std::vector<HelperProcess>) { }

void prepare_process()
{
    // What windows_init() of AK/Windows.h does for programs with LibMain, without the code page of the console.
    // Windows ends the use of sockets with the process, so there is no counterpart.
    static bool const once = [] {
        initiate_wsa();
        override_crt_invalid_parameter_handler();
        return true;
    }();
    (void)once;
}

}

#else

#    include <AK/ByteString.h>
#    include <AK/StringView.h>
#    include <LibWebView/Application.h>
#    include <LibWebView/Process.h>
#    include <LibWebView/ProcessManager.h>

#    include <algorithm>
#    include <cerrno>
#    include <chrono>
#    include <csignal>
#    include <cstdio>
#    include <cstdlib>
#    include <cstring>
#    include <dirent.h>
#    include <fcntl.h>
#    include <sys/wait.h>
#    include <thread>
#    include <unistd.h>

namespace solene {

void prepare_process() { }

namespace {

struct ProcEntry {
    pid_t pid { 0 };
    pid_t ppid { 0 };
    char state { 0 };
    uint64_t start_time { 0 };
    bool is_ladybird { false };
};

bool read_proc_entry(pid_t pid, ProcEntry& entry)
{
    auto stat_path = ByteString::formatted("/proc/{}/stat", pid);
    int fd = ::open(stat_path.characters(), O_RDONLY | O_CLOEXEC);
    if (fd < 0)
        return false;
    char buffer[512];
    ssize_t length = ::read(fd, buffer, sizeof(buffer) - 1);
    ::close(fd);
    if (length <= 0)
        return false;
    buffer[length] = '\0';
    char* open_paren = ::strchr(buffer, '(');
    char* close_paren = ::strrchr(buffer, ')');
    if (!open_paren || !close_paren || close_paren <= open_paren)
        return false;
    StringView comm { open_paren + 1, static_cast<size_t>(close_paren - open_paren - 1) };
    char state = 0;
    pid_t ppid = 0;
    unsigned long long start_time = 0;
    if (::sscanf(close_paren + 1,
            " %c %d %*d %*d %*d %*d %*u %*u %*u %*u %*u %*u %*u %*d %*d %*d %*d %*d %*d %llu",
            &state, &ppid, &start_time)
        != 3)
        return false;
    entry = ProcEntry { pid, ppid, state, static_cast<uint64_t>(start_time), comm.starts_with("ladybird-"sv) };
    return true;
}

bool process_running(HelperProcess const& helper)
{
    ProcEntry entry;
    if (!read_proc_entry(helper.pid, entry))
        return false;
    return entry.start_time == helper.start_time && entry.state != 'Z';
}

// The LibWebView zygote lives in a function-local static and is not tracked by the ProcessManager, so its
// socket stays open until this process exits. After the Application is destroyed, find every remaining
// ladybird-* descendant (including the zygote and any renderer it forked) and reap them with a short
// bounded wait rather than hanging the UI thread.
std::vector<HelperProcess> collect_ladybird_descendants()
{
    std::vector<ProcEntry> entries;
    std::vector<HelperProcess> result;
    DIR* directory = ::opendir("/proc");
    if (!directory)
        return result;
    auto self = ::getpid();
    while (auto* entry = ::readdir(directory)) {
        char* end = nullptr;
        long pid_value = ::strtol(entry->d_name, &end, 10);
        if (!end || *end != '\0' || pid_value <= 0)
            continue;
        ProcEntry parsed;
        if (!read_proc_entry(static_cast<pid_t>(pid_value), parsed))
            continue;
        entries.push_back(parsed);
    }
    ::closedir(directory);

    // Collect descendants of this process (the browser is a child subreaper for zygote copies).
    std::vector<pid_t> frontier { self };
    while (!frontier.empty()) {
        auto parent = frontier.back();
        frontier.pop_back();
        for (auto const& entry : entries) {
            if (entry.ppid != parent)
                continue;
            if (entry.is_ladybird)
                result.push_back(HelperProcess { entry.pid, entry.start_time });
            frontier.push_back(entry.pid);
        }
    }
    return result;
}
void append_unique_helpers(std::vector<HelperProcess>& destination, std::vector<HelperProcess> const& source)
{
    for (auto helper : source) {
        if (std::find_if(destination.begin(), destination.end(), [&](HelperProcess const& existing) {
                return existing.pid == helper.pid && existing.start_time == helper.start_time;
            })
            == destination.end())
            destination.push_back(helper);
    }
}

void poll_helper_exits(std::vector<HelperProcess>& helpers, std::chrono::steady_clock::time_point deadline)
{
    while (!helpers.empty()) {
        for (size_t i = 0; i < helpers.size();) {
            auto helper = helpers[i];
            int status = 0;
            pid_t result = ::waitpid(helper.pid, &status, WNOHANG);
            if (result == helper.pid) {
                helpers.erase(helpers.begin() + static_cast<ptrdiff_t>(i));
            } else if (result < 0 && errno == ECHILD) {
                // Not our direct child: gone once /proc no longer shows the same process running.
                if (!process_running(helper))
                    helpers.erase(helpers.begin() + static_cast<ptrdiff_t>(i));
                else
                    ++i;
            } else if (result == 0) {
                // If the same process just exited between waitpid and this check it
                // is now a zombie; keep it in the list so the next waitpid reaps it.
                ProcEntry current;
                if (!read_proc_entry(helper.pid, current) || current.start_time != helper.start_time)
                    helpers.erase(helpers.begin() + static_cast<ptrdiff_t>(i));
                else
                    ++i;
            } else if (result < 0 && errno == EINTR) {
                ++i;
            } else {
                if (!process_running(helper))
                    helpers.erase(helpers.begin() + static_cast<ptrdiff_t>(i));
                else
                    ++i;
            }
        }
        if (helpers.empty() || std::chrono::steady_clock::now() >= deadline)
            break;
        std::this_thread::sleep_for(std::chrono::milliseconds(5));
    }
}

}

std::vector<HelperProcess> collect_helper_processes()
{
    std::vector<HelperProcess> helpers;
    if (!WebView::Application::is_initialized())
        return helpers;
    WebView::Application::process_manager().for_each_process([&](WebView::Process& process) {
        switch (process.type()) {
        case WebView::ProcessType::Browser:
        case WebView::ProcessType::UI:
            break;
        default: {
            ProcEntry entry;
            if (read_proc_entry(process.pid(), entry) && entry.start_time != 0)
                helpers.push_back(HelperProcess { process.pid(), entry.start_time });
            break;
        }
        }
    });
    return helpers;
}

void reap_helper_processes(std::vector<HelperProcess> helpers)
{
    append_unique_helpers(helpers, collect_ladybird_descendants());
    if (helpers.empty())
        return;

    // Helpers normally exit as soon as the Application's IPC connections close. The zygote has no such
    // close path (its socket is in a function-local static), so give everyone a short grace period and
    // then terminate what remains. Every wait is non-blocking and bounded by one overall deadline; a
    // process stuck in an uninterruptible sleep cannot hang the UI thread. Start times guard against
    // signalling a recycled PID.
    auto started = std::chrono::steady_clock::now();
    poll_helper_exits(helpers, started + std::chrono::milliseconds(120));
    for (auto const& helper : helpers) {
        if (process_running(helper))
            (void)::kill(helper.pid, SIGTERM);
    }
    poll_helper_exits(helpers, started + std::chrono::milliseconds(350));
    for (auto const& helper : helpers) {
        if (process_running(helper))
            (void)::kill(helper.pid, SIGKILL);
    }
    poll_helper_exits(helpers, started + std::chrono::milliseconds(500));
    // Best effort final reap without blocking; read_proc_entry still detects running survivors.
    for (auto const& helper : helpers)
        (void)::waitpid(helper.pid, nullptr, WNOHANG);
}

}

#endif
