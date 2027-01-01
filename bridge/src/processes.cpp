// The engine's helper processes, and the server for remote developer tools.

#include "bridge_internal.h"

#include <LibCore/System.h>
#include <LibWebView/ProcessManager.h>

namespace solene {

namespace {

// The engine names a process after its executable, which says little and may change.
StringView kind_of(WebView::ProcessType type)
{
    using enum WebView::ProcessType;
    switch (type) {
    case Browser:
    case UI:
    case Hub:
        return "Browser"sv;
    case Compositor:
        return "Compositor"sv;
    case WebContent:
        return "WebContent"sv;
    case RequestServer:
        return "RequestServer"sv;
    case ImageDecoder:
        return "ImageDecoder"sv;
    case MediaServer:
        return "MediaServer"sv;
    case AudioServer:
        return "AudioServer"sv;
    case ScreenCaptureServer:
        return "ScreenCaptureServer"sv;
    case CameraServer:
        return "CameraServer"sv;
    case VideoDecoderServer:
        return "VideoDecoderServer"sv;
    case WebRTCClient:
        return "WebRTCClient"sv;
    }
    return "Other"sv;
}

}

void BridgeEngine::handle(commands::GetProcesses const& command)
{
    events::Processes result { .request_id = command.request_id };
    auto& manager = WebView::Application::process_manager();
    manager.update_all_process_statistics();
    manager.for_each_process_statistics([&](WebView::Process& process, Core::Platform::ProcessInfo const& info) {
        protocol::ProcessInfo entry {
            .pid = static_cast<u32>(info.pid),
            .kind = to_text(kind_of(process.type())),
            .title = process.title().has_value() ? process.title()->to_well_formed_utf8() : String {},
            .memory_bytes = info.memory_usage_bytes,
            .cpu_percent = info.cpu_percent,
        };
        for (auto const& [id, view] : m_views) {
            if (view->should_emit() && view->has_traversable() && view->web_content_pid() == info.pid)
                entry.views.append(id);
        }
        result.processes.append(move(entry));
    });
    reply_ok(command);
    emit(result);
}

void BridgeEngine::handle(commands::EndProcess const& command)
{
    auto& manager = WebView::Application::process_manager();
    auto pid = static_cast<pid_t>(command.pid);
    auto process = manager.find_process(pid);
    // The browser is in the list too, and it is this process.
    if (!process.has_value() || pid == Core::System::getpid()) {
        reply_error(command, Failure::InvalidRequest, "not a helper process"sv);
        return;
    }
    auto result = manager.terminate_child(process->child_id(), Core::Process::TerminationMode::Forceful);
    if (result.is_error())
        reply_error(command, Failure::Backend, MUST(String::formatted("{}", result.error())));
    else
        reply_ok(command);
}

void BridgeEngine::handle(commands::SetDevTools const& command)
{
    auto& application = WebView::Application::the();
    if (application.devtools_enabled() != command.enabled) {
        if (auto result = application.toggle_devtools_enabled(); result.is_error()) {
            reply_error(command, Failure::Backend, MUST(String::formatted("{}", result.error())));
            return;
        }
    }
    reply_ok(command);
    emit(events::DevTools {
        .request_id = command.request_id,
        .enabled = application.devtools_enabled(),
        .port = application.bound_devtools_port().value_or(0),
    });
}

}
