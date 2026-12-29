#pragma once

#include "bridge_internal.h"

#include <AK/LexicalPath.h>
#include <AK/StringBuilder.h>
#include <LibCore/Directory.h>
#include <LibGfx/VulkanContext.h>
#include <LibWebView/Utilities.h>

#include <functional>
#include <unistd.h>

namespace solene {

// The browser host: passes what LibWebView asks of its UI to the engine.
class BridgeApplication final : public WebView::Application {
    WEB_VIEW_APPLICATION(BridgeApplication)

public:
    BridgeApplication(Optional<ByteString> ladybird_binary_path, bool smoke_test, std::function<void()> on_signal, BridgeEngine* engine)
        : WebView::Application(std::move(ladybird_binary_path))
        , m_smoke_test(smoke_test)
        , m_on_signal(std::move(on_signal))
        , m_engine(engine)
    {
    }

    void detach_engine() { m_engine = nullptr; }

    virtual NonnullRefPtr<Core::Promise<ByteString>> ask_user_for_download_path(ByteString const& file) const override
    {
        if (m_engine)
            return m_engine->ask_user_for_download_path(file);
        return WebView::Application::ask_user_for_download_path(file);
    }

    virtual ErrorOr<LexicalPath> default_path_for_downloaded_file(ByteString const& file) const override
    {
        if (!m_smoke_test)
            return WebView::Application::default_path_for_downloaded_file(file);
        // Smoke tests run with headless_mode set, which bypasses the path
        // prompt and saves into the default downloads directory. Keep those
        // files inside a temporary directory instead of the user's Downloads.
        auto directory = ByteString::formatted("/tmp/solene-bridge-smoke-{}-downloads", getpid());
        auto created = Core::Directory::create(directory, Core::Directory::CreateDirectories::Yes);
        if (created.is_error())
            return created.release_error();
        StringBuilder name;
        for (size_t i = 0; i < file.length(); ++i) {
            char ch = file.characters()[i];
            name.append(ch == '/' || ch == '\\' || ch == 0 ? '_' : ch);
        }
        if (name.is_empty())
            name.append("download"sv);
        return LexicalPath::join(directory, name.to_byte_string());
    }

#if SOLENE_ENGINE_PATCHED
    virtual void password_saving_did_change() override
    {
        if (m_engine)
            m_engine->extensions_did_change(0);
    }
#endif

    virtual void extensions_did_change() override
    {
        if (m_engine)
            m_engine->extensions_did_change(0);
    }

    virtual void show_extension_install_prompt(WebView::ExtensionInstallPrompt const& prompt) override
    {
        if (m_engine)
            m_engine->handle_show_extension_install_prompt(prompt);
        else
            WebView::Application::show_extension_install_prompt(prompt);
    }

    virtual void show_extension_permission_prompt(WebView::ExtensionPermissionPrompt const& prompt) override
    {
        if (m_engine)
            m_engine->handle_show_extension_permission_prompt(prompt);
        else
            WebView::Application::show_extension_permission_prompt(prompt);
    }

    virtual void close_extension_permission_prompt(u64 request_id) override
    {
        if (m_engine)
            m_engine->handle_close_extension_permission_prompt(request_id);
    }

    virtual void show_extension_notice(String const& title, String const& text) override
    {
        if (m_engine)
            m_engine->handle_show_extension_notice(title, text);
        else
            WebView::Application::show_extension_notice(title, text);
    }

    // Extensions and the pages of the browser open tabs here; pages use `on_new_web_view`.
    virtual Optional<WebView::ViewImplementation&> open_blank_new_tab(Web::HTML::ActivateTab activate, WebView::ViewImplementation const* source, MayBePrivate may_be_private) const override
    {
        if (!m_engine)
            return {};
        return m_engine->open_blank_new_tab(activate == Web::HTML::ActivateTab::Yes, source, may_be_private == MayBePrivate::Yes);
    }

    virtual bool supports_picture_in_picture() const override { return true; }

    virtual OwnPtr<WebView::PictureInPictureWindow> create_picture_in_picture_window(WebView::WebContentPage& page, WebView::CanonicalTraversable& traversable, Gfx::IntSize video_size) override
    {
        if (m_engine)
            return m_engine->create_video_window(page, traversable, video_size);
        return {};
    }

    virtual OwnPtr<WebView::ExtensionPopup> create_extension_popup(WebView::ViewImplementation& owner_view, String extension_id) override
    {
        if (m_engine)
            return m_engine->create_extension_popup(owner_view, move(extension_id));
        return WebView::Application::create_extension_popup(owner_view, move(extension_id));
    }

    virtual OwnPtr<WebView::ExtensionSidebar> create_extension_sidebar(WebView::ViewImplementation& owner, u64 window_id, String extension_id) override
    {
        if (m_engine)
            return m_engine->create_extension_sidebar(owner, window_id, move(extension_id));
        return WebView::Application::create_extension_sidebar(owner, window_id, move(extension_id));
    }

    virtual void resolve_external_url_handler(URL::URL const&, WebView::ExternalURLHandlerCallback callback) const override
    {
        callback(make_ref_counted<HostURLHandler>(*this));
    }

    virtual NonnullOwnPtr<WebView::NotificationBackend> create_notification_backend() override
    {
        if (m_engine)
            return m_engine->create_notification_backend();
        return WebView::Application::create_notification_backend();
    }

    virtual Vector<String> browser_shortcuts() const override
    {
        if (m_engine)
            return m_engine->browser_shortcuts();
        return {};
    }

    virtual bool ui_places_tabs_in_windows() const override
    {
        return true;
    }

    virtual Optional<Gfx::GpuDeviceIdentity> platform_presentation_gpu_device() const override
    {
        if (m_smoke_test)
            return {};
        if (!m_probed_presentation_gpu) {
            m_probed_presentation_gpu = true;
            // Pick the same default discrete GPU the UI process presents on so the
            // compositor allocates dma-buf backing stores that Rune can import.
            auto context_or_error = Gfx::create_vulkan_context();
            if (!context_or_error.is_error()) {
                auto context = context_or_error.release_value();
                m_presentation_gpu_identity = context.device_identity;
            }
        }
        return m_presentation_gpu_identity;
    }

    virtual Optional<Gfx::DrmRenderNode> platform_presentation_render_node() const override
    {
        if (m_engine)
            return m_engine->presentation_render_node();
        return {};
    }

    virtual Vector<u64> platform_presentation_drm_format_modifiers() const override
    {
        if (m_engine)
            return m_engine->presentation_drm_format_modifiers();
        return {};
    }

private:
    // The host knows which app opens an address, so every address has a handler here.
    class HostURLHandler final : public WebView::ExternalURLHandler {
    public:
        explicit HostURLHandler(BridgeApplication const& application)
            : ExternalURLHandler({}, false)
            , m_application(application)
        {
        }

        // The engine skips its question for a mail address the user clicked. The host still decides.
        virtual void launch(URL::URL const& url, LaunchCallback on_launched) const override
        {
            if (m_application.m_engine)
                m_application.m_engine->report_external_link(url);
            on_launched(true);
        }

    private:
        BridgeApplication const& m_application;
    };

    // LibWebView registers process-wide SIGINT/SIGTERM handlers on the engine
    // thread. A library host must not silently tear down only the engine while
    // its UI thread keeps running, so forward the signal request to the host
    // and leave the engine alive until the host shuts it down.
    virtual void quit_for_signal() override
    {
        if (m_on_signal)
            m_on_signal();
    }

    mutable bool m_probed_presentation_gpu { false };
    mutable Optional<Gfx::GpuDeviceIdentity> m_presentation_gpu_identity;

    virtual void create_platform_options(WebView::BrowserOptions& browser_options, WebView::RequestServerOptions&, WebView::WebContentOptions& web_content_options) override
    {
        // The host has no popup blocker: requests become PopupRequested events.
        browser_options.allow_popups = WebView::AllowPopups::Yes;
        // Full Linux sandbox for every helper (bubblewrap is not used by LibWebView; helpers install
        // no_new_privs + Landlock + seccomp). Keep it explicit so a future default cannot weaken it.
        browser_options.disable_sandbox = WebView::DisableSandbox::No;
        if (m_smoke_test) {
            // Headless smoke tests only: test mode forces CPU painting, temporary profile and test helpers.
            browser_options.headless_mode = WebView::HeadlessMode::Test;
            browser_options.disable_sql_database = WebView::DisableSQLDatabase::Yes;
            browser_options.disable_zygote = WebView::DisableZygote::Yes;
            web_content_options.is_test_mode = WebView::IsTestMode::Yes;
        } else {
            // Normal application host: persistent profile passed with --profile-path, SQL cookies/database on,
            // normal painting/GPU feature decisions, and the WebContent zygote on.
            browser_options.disable_sql_database = WebView::DisableSQLDatabase::No;
            browser_options.disable_zygote = WebView::DisableZygote::No;
            web_content_options.is_test_mode = WebView::IsTestMode::No;
        }
    }

    virtual Core::EventLoop& create_platform_event_loop() override
    {
        return Core::EventLoop::current();
    }

    bool m_smoke_test { false };
    std::function<void()> m_on_signal;
    BridgeEngine* m_engine { nullptr };
};

}
