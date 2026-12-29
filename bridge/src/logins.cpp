// Login forms. The passwords belong to the host: nothing here stores or logs one.

#include "bridge_internal.h"

#include <LibURL/Parser.h>

namespace solene {

#if SOLENE_ENGINE_PATCHED
namespace {

String to_document_name(Web::HTML::CrossProcessId id)
{
    return MUST(String::formatted("{}-{}", id.namespace_id, id.local_id));
}

Optional<Web::HTML::CrossProcessId> parse_document_name(StringView name)
{
    auto separator = name.find('-');
    if (!separator.has_value())
        return {};
    auto namespace_id = name.substring_view(0, *separator).to_number<u64>();
    auto local_id = name.substring_view(*separator + 1).to_number<u64>();
    if (!namespace_id.has_value() || !local_id.has_value())
        return {};
    return Web::HTML::CrossProcessId { .namespace_id = *namespace_id, .local_id = *local_id };
}

protocol::LoginKind to_protocol(WebView::LoginKind kind)
{
    switch (kind) {
    case WebView::LoginKind::Login:
        return protocol::LoginKind::Login;
    case WebView::LoginKind::SignUp:
        return protocol::LoginKind::SignUp;
    case WebView::LoginKind::PasswordChange:
        return protocol::LoginKind::PasswordChange;
    }
    VERIFY_NOT_REACHED();
}

}
#endif

void BridgeView::install_login_callbacks()
{
#if SOLENE_ENGINE_PATCHED
    on_login_field_focus = [this](WebView::LoginField const& field) {
        if (!should_emit())
            return;
        auto position = to_widget_position(field.rect.location());
        m_engine.emit(events::LoginFieldFocused { {
            .view_id = m_bridge_id,
            .document = to_document_name(field.document_id),
            .origin = field.origin.serialize(),
            .x = static_cast<float>(position.x() / m_device_pixel_ratio),
            .y = static_cast<float>(position.y() / m_device_pixel_ratio),
            .width = static_cast<float>(field.rect.width() / m_device_pixel_ratio),
            .height = static_cast<float>(field.rect.height() / m_device_pixel_ratio),
            .is_password = field.is_password,
            .is_new_password = field.is_for_new_password,
            .by_user = field.is_given_by_user,
        } });
    };
    on_login_field_blur = [this](Web::HTML::CrossProcessId) {
        if (should_emit())
            m_engine.emit(events::LoginFieldBlurred { .view_id = m_bridge_id });
    };
    on_login_submit = [this](WebView::SubmittedLogin const& login) {
        if (!should_emit())
            return;
        m_engine.emit(events::LoginSubmitted { {
            .view_id = m_bridge_id,
            .origin = login.origin.serialize(),
            .kind = to_protocol(login.kind),
            .username = login.username.to_well_formed_utf8(),
            .password = login.password.to_well_formed_utf8(),
        } });
    };
#endif
}

void BridgeView::detach_login_callbacks()
{
#if SOLENE_ENGINE_PATCHED
    on_login_field_focus = nullptr;
    on_login_field_blur = nullptr;
    on_login_submit = nullptr;
#endif
}

void BridgeView::report_logins([[maybe_unused]] bool enabled)
{
#if SOLENE_ENGINE_PATCHED
    set_reports_login_forms(enabled);
#endif
}

void BridgeEngine::handle(commands::FillLogin const& command)
{
    auto* view = view_for(command);
    if (!view)
        return;
#if SOLENE_ENGINE_PATCHED
    auto document = parse_document_name(command.document);
    auto origin = URL::Parser::basic_parse(command.origin);
    if (!document.has_value() || !origin.has_value()) {
        reply_error(command, Failure::InvalidRequest, "invalid document or origin"sv);
        return;
    }
    // The engine compares the origin with that of the document itself, so a page that navigated gets nothing.
    if (view->fill_login(*document, origin->origin(), Utf16String::from_utf8(command.username), Utf16String::from_utf8(command.password)))
        reply_ok(command);
    else
        reply_error(command, Failure::InvalidRequest, "the page is no longer the one that asked"sv);
#else
    reply_needs_patched_engine(command);
#endif
}

}
