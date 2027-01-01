// Permission prompts, HTTP login and file picker dialogs.
#include "bridge_internal.h"

#include <AK/StringBuilder.h>
#include <AK/Utf16String.h>
#include <LibURL/Origin.h>
#include <LibWebCommon/HTML/SelectedFile.h>
#include <LibWebCommon/Permissions/Permissions.h>
#include <LibWebView/AuthenticationStore.h>
#include <LibWebView/Utilities.h>

#include <string>
#include <utility>
#include <vector>

namespace solene {

namespace {

protocol::PermissionKind kind_of(Web::Permissions::PermissionName name)
{
    switch (name) {
    case Web::Permissions::PermissionName::Camera:
        return protocol::PermissionKind::Camera;
    case Web::Permissions::PermissionName::Geolocation:
        return protocol::PermissionKind::Geolocation;
    case Web::Permissions::PermissionName::Microphone:
        return protocol::PermissionKind::Microphone;
    case Web::Permissions::PermissionName::Notifications:
        return protocol::PermissionKind::Notifications;
    }
    return protocol::PermissionKind::Camera;
}

Web::Permissions::PromptOutcome to_web(protocol::PermissionOutcome outcome)
{
    switch (outcome) {
    case protocol::PermissionOutcome::AllowAlways:
        return Web::Permissions::PromptOutcome::AllowAlways;
    case protocol::PermissionOutcome::AllowOnce:
        return Web::Permissions::PromptOutcome::AllowOnce;
    case protocol::PermissionOutcome::Block:
        return Web::Permissions::PromptOutcome::Block;
    case protocol::PermissionOutcome::Dismissed:
        return Web::Permissions::PromptOutcome::Dismissed;
    case protocol::PermissionOutcome::Ignored:
        return Web::Permissions::PromptOutcome::Ignored;
    case protocol::PermissionOutcome::Canceled:
        return Web::Permissions::PromptOutcome::Cancelled;
    }
    VERIFY_NOT_REACHED();
}

}

void BridgeEngine::handle_request_permission(u64 view_id, WebView::PermissionPromptRequest const& request,
    WebView::PermissionPromptCallback callback)
{
    auto* view = m_views.contains(view_id) ? m_views.at(view_id).get() : nullptr;
    if (!view || !view->should_emit() || !m_callback) {
        if (view && callback)
            callback(Web::Permissions::PromptOutcome::Cancelled);
        return;
    }

    auto permission_id = m_next_permission_id++;
    if (permission_id == 0)
        permission_id = m_next_permission_id++;
    m_pending_permissions.emplace(permission_id,
        PendingPermissionPrompt { view_id, request, std::move(callback) });

    emit(events::PermissionRequested { {
        .permission_id = permission_id,
        .view_id = view_id,
        .permission = kind_of(request.name),
        .kind = request.kind == WebView::PermissionPromptKind::Question
            ? protocol::PermissionPromptKind::Question
            : protocol::PermissionPromptKind::SystemDeniedNotice,
        .is_file = request.is_file,
        .show_os_hint = request.show_os_hint,
        .origin = request.is_file ? "file"_string : request.top_level_origin.serialize(),
    } });

    view->did_show_permission_prompt(request);
}

void BridgeEngine::handle_cancel_permission_prompts(u64 view_id)
{
    std::vector<u64> canceled;
    for (auto it = m_pending_permissions.begin(); it != m_pending_permissions.end();) {
        if (it->second.view_id == view_id) {
            canceled.push_back(it->first);
            it = m_pending_permissions.erase(it);
        } else {
            ++it;
        }
    }

    for (auto permission_id : canceled)
        emit(events::PermissionCanceled { .permission_id = permission_id, .view_id = view_id });
}

void BridgeEngine::handle(commands::AnswerPermission const& command)
{
    auto it = m_pending_permissions.find(command.permission_id);
    if (it == m_pending_permissions.end()) {
        reply_error(command, Failure::InvalidRequest, "unknown permission prompt"sv);
        return;
    }
    auto pending = std::move(it->second);
    m_pending_permissions.erase(it);
    auto view_it = m_views.find(pending.view_id);
    if (view_it != m_views.end() && pending.callback)
        pending.callback(to_web(command.outcome));
    reply_ok(command, pending.view_id);
}

void BridgeEngine::handle_request_authentication(u64 view_id,
    WebView::ViewImplementation::AuthenticationRequestId request_id, URL::URL const& url,
    WebView::ViewImplementation::NavigatesTopLevelTraversable navigates_top_level)
{
    auto* view = m_views.contains(view_id) ? m_views.at(view_id).get() : nullptr;
    if (!view)
        return;
    if (!view->should_emit() || !m_callback) {
        view->authentication_closed(request_id, Optional<WebView::AuthenticationStore::Credentials> {});
        return;
    }

    auto auth_id = m_next_auth_id++;
    if (auth_id == 0)
        auth_id = m_next_auth_id++;
    m_pending_auths.emplace(auth_id, PendingAuthentication { view_id, request_id });

    emit(events::AuthenticationRequested { {
        .auth_id = auth_id,
        .view_id = view_id,
        .url = url.serialize(),
        .navigates_top_level = navigates_top_level == WebView::ViewImplementation::NavigatesTopLevelTraversable::Yes,
    } });
}

void BridgeEngine::handle_cancel_authentication(u64 view_id,
    WebView::ViewImplementation::AuthenticationRequestId request_id)
{
    std::vector<u64> canceled;
    for (auto it = m_pending_auths.begin(); it != m_pending_auths.end();) {
        if (it->second.view_id == view_id && it->second.request_id == request_id) {
            canceled.push_back(it->first);
            it = m_pending_auths.erase(it);
        } else {
            ++it;
        }
    }

    for (auto auth_id : canceled)
        emit(events::AuthenticationCanceled { .auth_id = auth_id, .view_id = view_id });
}

void BridgeEngine::handle(commands::AnswerAuthentication const& command)
{
    auto it = m_pending_auths.find(command.auth_id);
    if (it == m_pending_auths.end()) {
        reply_error(command, Failure::InvalidRequest, "unknown authentication request"sv);
        return;
    }
    auto pending = it->second;
    m_pending_auths.erase(it);

    auto view_it = m_views.find(pending.view_id);
    if (view_it == m_views.end()) {
        reply_error(command, Failure::InvalidRequest, "unknown view"sv, pending.view_id);
        return;
    }

    Optional<WebView::AuthenticationStore::Credentials> credentials;
    if (command.accept)
        credentials = WebView::AuthenticationStore::Credentials { command.username.to_byte_string(), command.password.to_byte_string() };
    view_it->second->authentication_closed(pending.request_id, std::move(credentials));
    reply_ok(command, pending.view_id);
}

void BridgeEngine::handle_request_file_picker(u64 view_id, Web::HTML::FileFilter const& filters,
    Web::HTML::AllowMultipleFiles allow_multiple)
{
    auto* view = m_views.contains(view_id) ? m_views.at(view_id).get() : nullptr;
    if (!view)
        return;
    if (!view->should_emit() || !m_callback) {
        view->file_picker_closed(Vector<Web::HTML::SelectedFile> {});
        return;
    }

    StringBuilder accepted_types_builder;
    bool first = true;
    auto append_part = [&](StringView part) {
        if (part.is_empty() || accepted_types_builder.length() >= 4096)
            return;
        if (!first && accepted_types_builder.length() < 4096)
            accepted_types_builder.append(',');
        first = false;
        size_t remaining = 4096 > accepted_types_builder.length() ? 4096 - accepted_types_builder.length() : 0;
        size_t take = part.length() < remaining ? part.length() : remaining;
        if (take > 0)
            accepted_types_builder.append(part.characters_without_null_termination(), take);
    };

    for (size_t i = 0; i < filters.filters.size(); ++i) {
        filters.filters[i].visit(
            [&](Web::HTML::FileFilter::FileType const& type) {
                switch (type) {
                case Web::HTML::FileFilter::FileType::Audio:
                    append_part("audio/*"sv);
                    break;
                case Web::HTML::FileFilter::FileType::Image:
                    append_part("image/*"sv);
                    break;
                case Web::HTML::FileFilter::FileType::Video:
                    append_part("video/*"sv);
                    break;
                }
            },
            [&](Web::HTML::FileFilter::MimeType const& mime) {
                auto utf8 = mime.value.to_well_formed_utf8().to_byte_string();
                append_part(utf8.view());
            },
            [&](Web::HTML::FileFilter::Extension const& extension) {
                auto utf8 = extension.value.to_well_formed_utf8().to_byte_string();
                if (utf8.is_empty())
                    return;
                if (utf8.characters()[0] == '.') {
                    append_part(utf8.view());
                } else {
                    StringBuilder dotted;
                    dotted.append('.');
                    dotted.append(utf8.view());
                    auto value = dotted.to_byte_string();
                    append_part(value.view());
                }
            });
    }

    auto picker_id = m_next_file_picker_id++;
    if (picker_id == 0)
        picker_id = m_next_file_picker_id++;
    bool multiple = allow_multiple == Web::HTML::AllowMultipleFiles::Yes;
    m_pending_file_pickers.emplace(picker_id, PendingFilePicker { view_id, multiple });

    emit(events::FilePickerRequested { {
        .picker_id = picker_id,
        .view_id = view_id,
        .allow_multiple = multiple,
        .accepted_types = to_text(accepted_types_builder.string_view()),
    } });
}

// The page that asked is gone. An answer that comes later must not reach the next page that asks.
void BridgeEngine::withdraw_file_pickers(u64 view_id)
{
    auto removed = std::erase_if(m_pending_file_pickers, [&](auto const& entry) { return entry.second.view_id == view_id; });
    if (removed > 0)
        emit(events::FilePickerWithdrawn { .view_id = view_id });
}

void BridgeEngine::handle(commands::AnswerFilePicker const& command)
{
    auto it = m_pending_file_pickers.find(command.picker_id);
    if (it == m_pending_file_pickers.end()) {
        reply_error(command, Failure::InvalidRequest, "unknown file picker"sv);
        return;
    }
    auto pending = it->second;
    m_pending_file_pickers.erase(it);

    auto view_it = m_views.find(pending.view_id);
    if (view_it == m_views.end()) {
        reply_error(command, Failure::InvalidRequest, "unknown view"sv, pending.view_id);
        return;
    }

    Vector<Web::HTML::SelectedFile> selected_files;
    for (auto const& path : command.paths) {
        if (!pending.allow_multiple && !selected_files.is_empty())
            break;
        auto selected_or_error = WebView::create_selected_file(path.to_byte_string());
        if (selected_or_error.is_error())
            continue;
        selected_files.append(selected_or_error.release_value());
    }

    view_it->second->file_picker_closed(std::move(selected_files));
    reply_ok(command, pending.view_id);
}

void BridgeEngine::remove_pending_prompts_for_view(u64 view_id)
{
    for (auto it = m_pending_permissions.begin(); it != m_pending_permissions.end();) {
        if (it->second.view_id == view_id)
            it = m_pending_permissions.erase(it);
        else
            ++it;
    }
    for (auto it = m_pending_auths.begin(); it != m_pending_auths.end();) {
        if (it->second.view_id == view_id)
            it = m_pending_auths.erase(it);
        else
            ++it;
    }
    for (auto it = m_pending_file_pickers.begin(); it != m_pending_file_pickers.end();) {
        if (it->second.view_id == view_id)
            it = m_pending_file_pickers.erase(it);
        else
            ++it;
    }
}

}
