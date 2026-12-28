// Permission prompts, HTTP login and file picker dialogs. Owned by the permissions builder.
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

bool valid_utf8_without_nul(std::string const& value)
{
    solene_str text { value.data(), value.size() };
    return is_well_formed_utf8(text) && !contains_nul(text);
}

int32_t permission_name_code(Web::Permissions::PermissionName name)
{
    switch (name) {
    case Web::Permissions::PermissionName::Camera:
        return SOLENE_PERMISSION_CAMERA;
    case Web::Permissions::PermissionName::Geolocation:
        return SOLENE_PERMISSION_GEOLOCATION;
    case Web::Permissions::PermissionName::Microphone:
        return SOLENE_PERMISSION_MICROPHONE;
    case Web::Permissions::PermissionName::Notifications:
        return SOLENE_PERMISSION_NOTIFICATIONS;
    }
    return SOLENE_PERMISSION_CAMERA;
}

Optional<Web::Permissions::PromptOutcome> permission_outcome_from_code(int32_t outcome)
{
    switch (outcome) {
    case SOLENE_PERMISSION_OUTCOME_ALLOW_ALWAYS:
        return Web::Permissions::PromptOutcome::AllowAlways;
    case SOLENE_PERMISSION_OUTCOME_ALLOW_ONCE:
        return Web::Permissions::PromptOutcome::AllowOnce;
    case SOLENE_PERMISSION_OUTCOME_BLOCK:
        return Web::Permissions::PromptOutcome::Block;
    case SOLENE_PERMISSION_OUTCOME_DISMISSED:
        return Web::Permissions::PromptOutcome::Dismissed;
    case SOLENE_PERMISSION_OUTCOME_IGNORED:
        return Web::Permissions::PromptOutcome::Ignored;
    case SOLENE_PERMISSION_OUTCOME_CANCELLED:
        return Web::Permissions::PromptOutcome::Cancelled;
    default:
        return {};
    }
}

}

void BridgeEngine::handle_request_permission(solene_view_id view_id, WebView::PermissionPromptRequest const& request,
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

    ByteString origin;
    if (request.is_file)
        origin = ByteString { "file"sv };
    else
        origin = request.top_level_origin.serialize().to_byte_string();

    solene_event event {};
    event.type = SOLENE_EVENT_PERMISSION_REQUESTED;
    auto& payload = event.u.permission_requested;
    payload.permission_id = permission_id;
    payload.view_id = view_id;
    payload.permission = permission_name_code(request.name);
    payload.kind = request.kind == WebView::PermissionPromptKind::Question
        ? SOLENE_PERMISSION_PROMPT_QUESTION
        : SOLENE_PERMISSION_PROMPT_SYSTEM_DENIED;
    payload.is_file = request.is_file ? 1 : 0;
    payload.show_os_hint = request.show_os_hint ? 1 : 0;
    payload.origin = to_c_str(origin.view());
    emit(event);

    view->did_show_permission_prompt(request);
}

void BridgeEngine::handle_cancel_permission_prompts(solene_view_id view_id,
    ReadonlySpan<WebView::PermissionPromptRequest> requests)
{
    std::vector<solene_permission_id> cancelled;
    for (auto it = m_pending_permissions.begin(); it != m_pending_permissions.end();) {
        bool matches = false;
        if (it->second.view_id == view_id) {
            for (auto const& request : requests) {
                if (it->second.request.is_same_request_as(request)) {
                    matches = true;
                    break;
                }
            }
        }
        if (matches) {
            cancelled.push_back(it->first);
            it = m_pending_permissions.erase(it);
        } else {
            ++it;
        }
    }

    for (auto permission_id : cancelled) {
        solene_event event {};
        event.type = SOLENE_EVENT_PERMISSION_CANCELLED;
        event.u.permission_cancelled.permission_id = permission_id;
        event.u.permission_cancelled.view_id = view_id;
        emit(event);
    }
}

void BridgeEngine::handle_answer_permission(Command const& command)
{
    auto it = m_pending_permissions.find(command.permission_id);
    if (it == m_pending_permissions.end()) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, 0, 0, "unknown permission prompt"sv);
        return;
    }
    auto outcome = permission_outcome_from_code(command.flag);
    if (!outcome.has_value()) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "invalid permission outcome"sv);
        return;
    }

    auto pending = std::move(it->second);
    m_pending_permissions.erase(it);
    auto view_it = m_views.find(pending.view_id);
    if (view_it != m_views.end() && pending.callback)
        pending.callback(*outcome);
    emit_reply(command.request_id, SOLENE_STATUS_OK, pending.view_id);
}

void BridgeEngine::handle_request_authentication(solene_view_id view_id,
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

    auto serialized_url = url.serialize().to_byte_string();
    solene_event event {};
    event.type = SOLENE_EVENT_AUTH_REQUESTED;
    auto& payload = event.u.auth_requested;
    payload.auth_id = auth_id;
    payload.view_id = view_id;
    payload.navigates_top_level = navigates_top_level == WebView::ViewImplementation::NavigatesTopLevelTraversable::Yes ? 1 : 0;
    payload.reserved = 0;
    payload.url = to_c_str(serialized_url.view());
    emit(event);
}

void BridgeEngine::handle_cancel_authentication(solene_view_id view_id,
    WebView::ViewImplementation::AuthenticationRequestId request_id)
{
    std::vector<solene_auth_id> cancelled;
    for (auto it = m_pending_auths.begin(); it != m_pending_auths.end();) {
        if (it->second.view_id == view_id && it->second.request_id == request_id) {
            cancelled.push_back(it->first);
            it = m_pending_auths.erase(it);
        } else {
            ++it;
        }
    }

    for (auto auth_id : cancelled) {
        solene_event event {};
        event.type = SOLENE_EVENT_AUTH_CANCELLED;
        event.u.auth_cancelled.auth_id = auth_id;
        event.u.auth_cancelled.view_id = view_id;
        emit(event);
    }
}

void BridgeEngine::handle_answer_authentication(Command const& command)
{
    if (command.flag != 0
        && (!valid_utf8_without_nul(command.text) || !valid_utf8_without_nul(command.text2))) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "invalid credentials"sv);
        return;
    }

    auto it = m_pending_auths.find(command.auth_id);
    if (it == m_pending_auths.end()) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, 0, 0, "unknown authentication request"sv);
        return;
    }
    auto pending = it->second;
    m_pending_auths.erase(it);

    auto view_it = m_views.find(pending.view_id);
    if (view_it == m_views.end()) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, pending.view_id, 0, "unknown view"sv);
        return;
    }

    if (command.flag != 0) {
        WebView::AuthenticationStore::Credentials credentials {
            ByteString { StringView { command.text.data(), command.text.size() } },
            ByteString { StringView { command.text2.data(), command.text2.size() } },
        };
        view_it->second->authentication_closed(pending.request_id,
            Optional<WebView::AuthenticationStore::Credentials> { std::move(credentials) });
    } else {
        view_it->second->authentication_closed(pending.request_id,
            Optional<WebView::AuthenticationStore::Credentials> {});
    }
    emit_reply(command.request_id, SOLENE_STATUS_OK, pending.view_id);
}

void BridgeEngine::handle_request_file_picker(solene_view_id view_id, Web::HTML::FileFilter const& filters,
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
    auto accepted_types = accepted_types_builder.to_byte_string();

    auto picker_id = m_next_file_picker_id++;
    if (picker_id == 0)
        picker_id = m_next_file_picker_id++;
    bool multiple = allow_multiple == Web::HTML::AllowMultipleFiles::Yes;
    m_pending_file_pickers.emplace(picker_id, PendingFilePicker { view_id, multiple });

    solene_event event {};
    event.type = SOLENE_EVENT_FILE_PICKER_REQUESTED;
    auto& payload = event.u.file_picker_requested;
    payload.picker_id = picker_id;
    payload.view_id = view_id;
    payload.allow_multiple = multiple ? 1 : 0;
    payload.reserved = 0;
    payload.accepted_types = to_c_str(accepted_types.view());
    emit(event);
}

void BridgeEngine::handle_answer_file_picker(Command const& command)
{
    for (auto const& path : command.paths) {
        solene_str value { path.data(), path.size() };
        if (path.empty() || path[0] != '/' || contains_nul(value) || !is_well_formed_utf8(value)) {
            emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "invalid file path"sv);
            return;
        }
    }

    auto it = m_pending_file_pickers.find(command.file_picker_id);
    if (it == m_pending_file_pickers.end()) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "unknown file picker"sv);
        return;
    }
    auto pending = it->second;
    m_pending_file_pickers.erase(it);

    auto view_it = m_views.find(pending.view_id);
    if (view_it == m_views.end()) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, pending.view_id, 0, "unknown view"sv);
        return;
    }

    Vector<Web::HTML::SelectedFile> selected_files;
    for (auto const& path : command.paths) {
        if (!pending.allow_multiple && !selected_files.is_empty())
            break;
        ByteString byte_path { path.data(), path.size() };
        auto selected_or_error = WebView::create_selected_file(byte_path);
        if (selected_or_error.is_error())
            continue;
        selected_files.append(selected_or_error.release_value());
    }

    view_it->second->file_picker_closed(std::move(selected_files));
    emit_reply(command.request_id, SOLENE_STATUS_OK, pending.view_id);
}

void BridgeEngine::remove_pending_prompts_for_view(solene_view_id view_id)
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
