/*
 * Minimal host for the fetched Ladybird engine SDK.
 *
 * Links LibWebView out of the installed SDK, loads https://example.com in a
 * headless view, saves a full-page PNG screenshot, and exits 0 only when both
 * the load and the screenshot succeeded.
 */

#include <AK/ByteBuffer.h>
#include <AK/ByteString.h>
#include <AK/Error.h>
#include <AK/Format.h>
#include <AK/Function.h>
#include <AK/LexicalPath.h>
#include <AK/Optional.h>
#include <AK/Random.h>
#include <AK/ScopeGuard.h>
#include <AK/String.h>
#include <AK/StringView.h>
#include <AK/Time.h>
#include <AK/Types.h>
#include <AK/Vector.h>
#include <LibCore/Directory.h>
#include <LibCore/Environment.h>
#include <LibCore/EventLoop.h>
#include <LibCore/File.h>
#include <LibCore/Promise.h>
#include <LibCore/StandardPaths.h>
#include <LibCore/ThreadEventQueue.h>
#include <LibCore/Timer.h>
#include <LibFileSystem/FileSystem.h>
#include <LibGfx/SystemTheme.h>
#include <LibMain/Main.h>
#include <LibURL/Parser.h>
#include <LibURL/URL.h>
#include <LibWebView/Application.h>
#include <LibWebView/CanonicalDocument.h>
#include <LibWebView/CanonicalTraversable.h>
#include <LibWebView/HeadlessWebView.h>
#include <LibWebView/Utilities.h>
#include <LibWebView/ViewImplementation.h>

#include <errno.h>
#include <initializer_list>
#include <string.h>

namespace {

constexpr unsigned screenshot_timeout_seconds = 60;
constexpr StringView target_url_string = "https://example.com"sv;

struct Options {
    ByteString output_path { "sdk-smoke.png" };
    Optional<ByteString> sdk_directory;
    bool show_help { false };
};

class SmokeApplication final : public WebView::Application {
    WEB_VIEW_APPLICATION(SmokeApplication)

public:
    explicit SmokeApplication(Optional<ByteString> ladybird_binary_path)
        : WebView::Application(move(ladybird_binary_path))
    {
    }

private:
    virtual void create_platform_options(WebView::BrowserOptions& browser_options, WebView::RequestServerOptions&, WebView::WebContentOptions& web_content_options) override
    {
        browser_options.headless_mode = WebView::HeadlessMode::Test;
        browser_options.disable_sql_database = WebView::DisableSQLDatabase::Yes;
        web_content_options.is_test_mode = WebView::IsTestMode::Yes;
    }

    virtual Core::EventLoop& create_platform_event_loop() override
    {
        return Core::EventLoop::current();
    }

    virtual bool should_coordinate_browser_process() const override
    {
        return false;
    }
};

void print_usage()
{
    warnln("usage: sdk-smoke [--output <path>] [--sdk <sdk-dir>]");
    warnln();
    warnln("Loads https://example.com with an installed Solene engine SDK and saves a PNG screenshot.");
    warnln("  --output <path>  output PNG path (default: sdk-smoke.png)");
    warnln("  --sdk <dir>      fetched SDK directory containing bin/, libexec/ and share/Lagom/");
    warnln("                   (default: {})", SOLENE_ENGINE_SDK_DIR);
}

bool parse_options(Main::Arguments const& arguments, Options& options)
{
    auto const& strings = arguments.strings;
    for (size_t i = 1; i < strings.size(); ++i) {
        auto argument = strings[i];

        if (argument == "--help"sv || argument == "-h"sv) {
            options.show_help = true;
            print_usage();
            return true;
        }
        if (argument == "--output"sv) {
            if (i + 1 >= strings.size()) {
                warnln("error: --output requires a path");
                print_usage();
                return false;
            }
            options.output_path = ByteString { strings[++i] };
            continue;
        }
        if (argument.starts_with("--output="sv)) {
            auto value = argument.substring_view("--output="sv.length());
            options.output_path = ByteString { value };
            continue;
        }
        if (argument == "--sdk"sv) {
            if (i + 1 >= strings.size()) {
                warnln("error: --sdk requires a directory");
                print_usage();
                return false;
            }
            options.sdk_directory = ByteString { strings[++i] };
            continue;
        }
        if (argument.starts_with("--sdk="sv)) {
            auto value = argument.substring_view("--sdk="sv.length());
            options.sdk_directory = ByteString { value };
            continue;
        }

        warnln("error: unknown argument '{}'", argument);
        print_usage();
        return false;
    }

    if (options.output_path.is_empty()) {
        warnln("error: output path must not be empty");
        return false;
    }
    if (options.sdk_directory.has_value() && options.sdk_directory->is_empty()) {
        warnln("error: SDK directory must not be empty");
        return false;
    }
    return true;
}

bool validate_sdk_directory(ByteString const& sdk_directory)
{
    auto bin_path = LexicalPath::join(sdk_directory, "bin"sv).string();
    auto libexec_path = LexicalPath::join(sdk_directory, "libexec"sv).string();
    auto theme_path = LexicalPath::join(sdk_directory, "share"sv, "Lagom"sv, "themes"sv, "Default.ini"sv).string();

    bool valid = true;
    if (!FileSystem::is_directory(bin_path)) {
        warnln("error: SDK bin directory is missing: {}", bin_path);
        valid = false;
    }
    if (!FileSystem::is_directory(libexec_path)) {
        warnln("error: SDK libexec directory is missing: {}", libexec_path);
        valid = false;
    }
    if (!FileSystem::is_regular_file(theme_path)) {
        warnln("error: SDK theme file is missing: {}", theme_path);
        valid = false;
    }
    return valid;
}

bool create_temp_directory(ByteString& directory)
{
    directory = ByteString::formatted("{}/solene-sdk-smoke-{}", Core::StandardPaths::tempfile_directory(), generate_random_uuid());
    if (auto result = Core::Directory::create(directory, Core::Directory::CreateDirectories::Yes); result.is_error()) {
        warnln("error: failed to create temporary directory '{}': {}", directory, result.error());
        return false;
    }
    return true;
}

void remove_temp_directory(ByteString const& directory)
{
    for (int attempt = 1; attempt <= 10; ++attempt) {
        auto result = FileSystem::remove(directory, FileSystem::RecursionMode::Allowed);
        if (!result.is_error() || !FileSystem::exists(directory))
            return;
        if (result.error().is_errno() && result.error().code() == ENOENT)
            return;
        if (attempt == 10)
            warnln("warning: could not remove temporary directory '{}': {}", directory, result.error());
    }
}

bool set_temp_environment(ByteString const& directory)
{
    for (auto name : { "XDG_CONFIG_HOME"sv, "XDG_DATA_HOME"sv, "XDG_CACHE_HOME"sv, "APPDATA"sv, "LOCALAPPDATA"sv }) {
        if (auto result = Core::Environment::set(name, directory, Core::Environment::Overwrite::Yes); result.is_error()) {
            warnln("error: failed to set {} to '{}': {}", name, directory, result.error());
            return false;
        }
    }
    return true;
}

bool wait_until(Core::EventLoop& event_loop, bool const& timed_out, Function<bool()> condition, unsigned timeout_seconds, StringView description)
{
    if (!timed_out)
        event_loop.spin_until([&] { return condition() || timed_out; });

    if (condition())
        return true;
    if (timed_out)
        warnln("error: timed out after {} seconds waiting for {}", timeout_seconds, description);
    else
        warnln("error: stopped waiting for {}", description);
    return false;
}

bool check_png_file(ByteString const& path)
{
    auto file_result = Core::File::open(path, Core::File::OpenMode::Read);
    if (file_result.is_error()) {
        warnln("error: failed to open screenshot '{}': {}", path, file_result.error());
        return false;
    }

    auto file = file_result.release_value();
    auto bytes_result = file->read_until_eof();
    if (bytes_result.is_error()) {
        warnln("error: failed to read screenshot '{}': {}", path, bytes_result.error());
        return false;
    }

    auto bytes = bytes_result.release_value();
    auto data = bytes.bytes();
    static constexpr u8 png_magic[] { 0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a };
    if (data.size() < sizeof(png_magic) || __builtin_memcmp(data.data(), png_magic, sizeof(png_magic)) != 0) {
        warnln("error: '{}' is not a PNG file", path);
        return false;
    }
    return true;
}

bool run_smoke(Core::EventLoop& event_loop, StringView output_path)
{
    // State the view callbacks refer to outlives the view below.
    bool timed_out = false;
    size_t load_count = 0;
    Optional<URL::URL> last_loaded_url;
    Optional<ErrorOr<LexicalPath>> screenshot_result;
    RefPtr<Core::Promise<LexicalPath>> screenshot_promise;

    auto theme_path = LexicalPath::join(WebView::s_ladybird_resource_root, "themes"sv, "Default.ini"sv);
    auto theme = Gfx::load_system_theme(theme_path.string());
    if (theme.is_error()) {
        warnln("error: failed to load theme '{}': {}", theme_path, theme.error());
        return false;
    }

    auto view_or_error = WebView::HeadlessWebView::try_create(theme.release_value(), { 800, 600 });
    if (view_or_error.is_error()) {
        warnln("error: failed to create headless view: {}", view_or_error.error());
        return false;
    }
    auto view = view_or_error.release_value();

    auto timeout_timer = Core::Timer::create_single_shot(AK::Duration::from_seconds(screenshot_timeout_seconds), [&] {
        timed_out = true;
    });
    timeout_timer->start();

    view->on_load_finish = [&](URL::URL const& url) {
        ++load_count;
        last_loaded_url = url;
    };

    // Wait out the initial about:blank load; navigating before it completes would drop the navigation.
    if (!wait_until(event_loop, timed_out, [&] { return load_count >= 1; }, screenshot_timeout_seconds, "the initial about:blank load"sv))
        return false;

    auto target_url = URL::Parser::basic_parse(target_url_string);
    if (!target_url.has_value()) {
        warnln("error: failed to parse {}", target_url_string);
        return false;
    }

    auto load_count_before_navigation = load_count;
    view->load_from_browser_ui(*target_url);

    if (!wait_until(event_loop, timed_out, [&] { return load_count > load_count_before_navigation; }, screenshot_timeout_seconds, "https://example.com to finish loading"sv))
        return false;

    bool loaded_example_com = last_loaded_url.has_value()
        && last_loaded_url->scheme() == "https"sv
        && last_loaded_url->host().has_value()
        && last_loaded_url->serialized_host() == "example.com"sv;
    if (!loaded_example_com) {
        if (last_loaded_url.has_value())
            warnln("error: navigation finished at '{}' instead of {}", last_loaded_url->serialize(), target_url_string);
        else
            warnln("error: navigation finished without a URL");
        return false;
    }

    if (view->has_traversable() && view->traversable().active_document().creation_url() == URL::about_error()) {
        warnln("error: https://example.com failed to load (error page)");
        return false;
    }

    screenshot_promise = view->take_screenshot(WebView::ViewImplementation::ScreenshotType::Full);
    screenshot_promise
        ->when_resolved([&](LexicalPath const& path) {
            screenshot_result = path;
        })
        .when_rejected([&](Error& error) {
            screenshot_result = move(error);
        });

    if (!wait_until(event_loop, timed_out, [&] { return screenshot_result.has_value(); }, screenshot_timeout_seconds, "the screenshot to be taken"sv)) {
        screenshot_promise->on_resolution = nullptr;
        screenshot_promise->on_rejection = nullptr;
        return false;
    }

    timeout_timer->stop();

    if (screenshot_result->is_error()) {
        warnln("error: failed to take screenshot: {}", screenshot_result->error());
        return false;
    }

    auto screenshot_path = screenshot_result->release_value();
    auto requested_path = LexicalPath { ByteString { output_path } };
    if (!(screenshot_path.string() == requested_path.string())) {
        warnln("error: screenshot was written to '{}' instead of requested '{}'", screenshot_path.string(), requested_path.string());
        return false;
    }
    if (!check_png_file(requested_path.string()))
        return false;

    outln("saved screenshot to {}", requested_path.string());
    return true;
}

}

ErrorOr<int> ladybird_main(Main::Arguments arguments)
{
    Options options;
    if (!parse_options(arguments, options))
        return 1;
    if (options.show_help)
        return 0;

    ByteString sdk_directory;
    if (options.sdk_directory.has_value())
        sdk_directory = options.sdk_directory.value();
    else
        sdk_directory = ByteString { SOLENE_ENGINE_SDK_DIR };

    if (!validate_sdk_directory(sdk_directory))
        return 1;

    auto sdk_bin_directory = LexicalPath::join(sdk_directory, "bin"sv).string();

    ByteString temp_directory;
    if (!create_temp_directory(temp_directory))
        return 1;
    ScopeGuard cleanup_temp_directory = [&] {
        remove_temp_directory(temp_directory);
    };

    if (!set_temp_environment(temp_directory))
        return 1;

    int exit_code = 1;
    {
        Core::EventLoop event_loop;

        // Application keeps the arguments it is created with, so this vector outlives the application.
        Vector<StringView> app_argument_strings;
        app_argument_strings.append(arguments.strings.is_empty() ? "sdk-smoke"sv : arguments.strings[0]);
        app_argument_strings.append("--temporary-profile"sv);
        app_argument_strings.append("--screenshot-path"sv);
        app_argument_strings.append(options.output_path.view());

        Main::Arguments app_arguments {
            .argc = 0,
            .argv = nullptr,
            .strings = app_argument_strings.span(),
        };

        {
            auto app_or_error = SmokeApplication::create(app_arguments, Optional<ByteString> { sdk_bin_directory });
            if (app_or_error.is_error()) {
                warnln("error: failed to initialize the WebView application: {}", app_or_error.error());
            } else {
                auto app = app_or_error.release_value();
                if (run_smoke(event_loop, options.output_path))
                    exit_code = 0;
            }
        }

        // Drop queued callbacks and retained receivers before the event loop goes away, as the tests do.
        Core::ThreadEventQueue::destroy_current();
    }

    return exit_code;
}
