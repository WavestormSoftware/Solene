// Why a page did not load. LibWebView tells the reason only in the text of its error page, so it is read from there.

#include "bridge_internal.h"

#include <LibFetch/Loader/ContentBlocker.h>
#include <LibURL/Parser.h>

namespace solene {

namespace {

// The page answers at once or not at all.
constexpr auto REASON_LIMIT = AK::Duration::from_seconds(1);

// "Load failed: Unable to connect" is "Unable to connect", an HTTP error stays as it is.
Optional<String> reason_in(StringView line)
{
    line = line.trim_whitespace();
    for (auto prefix : { "Load failed: "sv, "Request finished with error: "sv }) {
        if (line.starts_with(prefix))
            line = line.substring_view(prefix.length());
    }
    if (line.is_empty())
        return {};
    return to_text(line);
}

// The page shows a heading, then the reason. A certificate page shows a general warning there, and says less than its
// title does.
Optional<String> reason_in_text(StringView text)
{
    auto seen_heading = false;
    for (auto line : text.lines()) {
        if (line.is_whitespace())
            continue;
        if (seen_heading)
            return line.contains("verify the site"sv) ? Optional<String> {} : reason_in(line);
        seen_heading = true;
    }
    return {};
}

}

// Tells the host once the reason is known, or with the title of the error page when it stays unknown.
void BridgeView::report_load_failure()
{
    auto failure = ++m_failure_id;
    m_failure_is_pending = true;
    auto finish = [engine = &m_engine, lifetime = m_engine.lifetime_token(), view_id = m_bridge_id, failure](Optional<String> reason) {
        auto alive = lifetime.lock();
        if (!alive)
            return;
        if (auto* view = engine->find_bridge_view(view_id))
            view->finish_load_failure(failure, move(reason));
    };

    m_failure_deadline = Core::Timer::create_single_shot(REASON_LIMIT, [finish] { finish({}); });
    m_failure_deadline->start();
    auto text = request_internal_page_info(WebView::PageInfoType::Text);
    text->when_resolved([finish](String const& text) { finish(reason_in_text(text)); });
    text->when_rejected([finish](Error const&) { finish({}); });
}

// The engine has the same words for a filter list, a forbidden port and a rule of the page.
bool BridgeView::is_blocked_by_filters() const
{
    auto url = URL::Parser::basic_parse(m_tracked.final_url);
    if (!url.has_value() || !content_blocking_snapshot().enabled())
        return false;
    using Web::ContentBlocker;
    return ContentBlocker::the().is_filtered(*url, *url, ContentBlocker::ResourceType::Document, "GET"sv);
}

void BridgeView::finish_load_failure(u64 failure, Optional<String> reason)
{
    // The view may load something else by now, or have failed again.
    if (!m_failure_is_pending || failure != m_failure_id)
        return;
    m_failure_is_pending = false;
    m_failure_deadline->stop();
    if (reason == "Request was blocked"sv && is_blocked_by_filters())
        reason = "Blocked by the content blocker"_string;
    if (reason.has_value())
        m_tracked.failure_message = reason.release_value();
    if (should_emit())
        m_engine.emit(events::LoadFailed { .view_id = m_bridge_id, .url = m_tracked.final_url, .message = m_tracked.failure_message });
}

}
