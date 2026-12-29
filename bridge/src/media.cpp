// Sound, what is playing, and what the page uses: camera, microphone, location.

#include "bridge_internal.h"

#include <LibWebView/MediaSessionCoordinator.h>

namespace solene {

using MediaAction = Web::Bindings::MediaSessionAction;

void BridgeView::install_media_callbacks()
{
    on_tab_indicator_change = [this](WebView::TabIndicator, bool) {
        report_indicators();
    };
}

void BridgeView::detach_media_callbacks()
{
    on_tab_indicator_change = nullptr;
}

void BridgeView::report_indicators()
{
    using WebView::TabIndicator;
    protocol::Indicators indicators {
        .playing_audio = tab_indicator_visible(TabIndicator::PlayingAudio),
        .muted = page_mute_state() == Web::HTML::MuteState::Muted,
        .camera = tab_indicator_visible(TabIndicator::UsingCamera),
        .microphone = tab_indicator_visible(TabIndicator::UsingMicrophone),
        .location = tab_indicator_visible(TabIndicator::UsingLocation),
    };
    if (m_features.indicators == indicators)
        return;
    m_features.indicators = indicators;
    if (should_emit())
        m_engine.emit(events::IndicatorsChanged { .view_id = m_bridge_id, .indicators = indicators });
}

void BridgeEngine::initialize_media()
{
#if SOLENE_ENGINE_PATCHED
    WebView::Application::the().media_session_coordinator().on_view_state_change = [this](u64 internal_view_id) {
        report_media(internal_view_id);
    };
#endif
}

void BridgeEngine::shutdown_media()
{
#if SOLENE_ENGINE_PATCHED
    WebView::Application::the().media_session_coordinator().on_view_state_change = nullptr;
#endif
}

// A view without a title and without playback has no media any more.
void BridgeEngine::report_media(u64 internal_view_id)
{
    auto* view = find_bridge_view_for_internal(internal_view_id);
    if (!view || !view->should_emit())
        return;
    protocol::MediaInfo info { .view_id = view->bridge_id() };
    if (auto state = WebView::Application::the().media_session_coordinator().state_for_view(internal_view_id); state.has_value()) {
        // The engine hides what plays in a private window from the desktop, but this goes to that window itself.
        info.title = view->is_private() == WebView::IsPrivate::Yes ? view->title().to_well_formed_utf8() : state->title;
        info.artist = state->artist;
        info.playing = state->playback_state == Web::Bindings::MediaSessionPlaybackState::Playing;
        info.can_previous = state->supported_actions.contains_slow(MediaAction::Previoustrack);
        info.can_next = state->supported_actions.contains_slow(MediaAction::Nexttrack);
    }
    emit(events::MediaChanged { move(info) });
}

void BridgeEngine::handle(commands::SetMuted const& command)
{
    if (auto* view = view_for(command)) {
        view->set_page_mute_state(command.muted ? Web::HTML::MuteState::Muted : Web::HTML::MuteState::Unmuted);
        reply_ok(command);
        view->report_indicators();
    }
}

void BridgeEngine::handle(commands::SetVolume const& command)
{
    auto* view = view_for(command);
    if (!view)
        return;
    if (!(command.volume >= 0.0 && command.volume <= 1.0)) {
        reply_error(command, Failure::InvalidRequest, "the volume goes from 0 to 1"sv);
        return;
    }
#if SOLENE_ENGINE_PATCHED
    view->set_page_volume(command.volume);
    reply_ok(command);
#else
    reply_needs_patched_engine(command);
#endif
}

void BridgeEngine::handle(commands::MediaCommand const& command)
{
    auto* view = view_for(command);
    if (!view)
        return;
    auto& coordinator = WebView::Application::the().media_session_coordinator();
    if (!coordinator.state_for_view(view->view_id()).has_value()) {
        reply_error(command, Failure::InvalidRequest, "the page has no media"sv);
        return;
    }
    auto action = [&] {
        switch (command.action) {
        case protocol::MediaCommand::Play:
            return MediaAction::Play;
        case protocol::MediaCommand::Pause:
            return MediaAction::Pause;
        case protocol::MediaCommand::Previous:
            return MediaAction::Previoustrack;
        case protocol::MediaCommand::Next:
            return MediaAction::Nexttrack;
        }
        VERIFY_NOT_REACHED();
    }();
    coordinator.handle_action_for_view(view->view_id(), action);
    reply_ok(command);
}

}
