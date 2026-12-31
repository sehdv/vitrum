/* A window of vitrum glass in plain C and Win32.
 *
 * Build from the repository root, in the "x64 Native Tools Command Prompt for VS":
 *
 *   cargo build --release -p vitrum-capi
 *   cl /W4 /WX /std:c11 /I crates\vitrum-capi\include examples\c\glass.c /Fotarget\release\glass.obj /Fetarget\release\glass.exe /link target\release\vitrum_capi.dll.lib user32.lib
 *   target\release\glass.exe --seconds 20
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <windows.h>
#include <windowsx.h>

#include "vitrum.h"

#define WIDTH 800
#define HEIGHT 560
#define STEP_TIMER 1
#define END_TIMER 2

static VitrumEngine *engine;
static int exit_code;

/* Prints the failed call and remembers that the program failed. */
static int check(VitrumResult result, const char *call, int line)
{
    static const char *const names[] = {"OK", "NULL", "BAD_WINDOW", "UNKNOWN_NAME",
                                        "BAD_SIZE", "BAD_VALUE", "PANIC"};
    if (result == VITRUM_RESULT_OK)
        return 1;
    fprintf(stderr, "glass.c:%d: %s: VITRUM_RESULT_%s\n", line, call,
            (unsigned)result < sizeof names / sizeof names[0] ? names[result] : "?");
    exit_code = 1;
    return 0;
}
#define CHECK(call) check((call), #call, __LINE__)

/* Every 3 s: next preset, own look, a lens, liquid corners, film effect, and again. */
static int next_step(HWND window)
{
    static unsigned step, preset;
    VitrumLook look;
    VitrumLens lens;
    VitrumLiquid liquid;
    VitrumEffects effects;

    switch (step++ % 5) {
    case 0: /* also takes away what the last round added */
        preset = (preset + 1) % vitrum_preset_count();
        return CHECK(vitrum_look_preset(vitrum_preset_name(preset), &look, sizeof look))
            && CHECK(vitrum_set_look(engine, &look, 1))
            && CHECK(vitrum_set_lens(engine, window, 0, NULL, 1))
            && CHECK(vitrum_liquid_init(&liquid, sizeof liquid))
            && CHECK(vitrum_set_liquid(engine, window, &liquid))
            && CHECK(vitrum_effects_init(&effects, sizeof effects))
            && CHECK(vitrum_set_effects(engine, window, &effects));
    case 1:
        if (!CHECK(vitrum_look_init(&look, sizeof look)))
            return 0;
        look.frost = 0.8f; /* the blur */
        look.tint = 0.4f;
        look.has_tint_color = 1;
        look.tint_color[0] = 0.1f; /* red, green, blue */
        look.tint_color[1] = 0.4f;
        look.tint_color[2] = 0.9f;
        return CHECK(vitrum_set_look(engine, &look, 1));
    case 2:
        if (!CHECK(vitrum_lens_init(&lens, sizeof lens)))
            return 0;
        lens.x = 250;
        lens.y = 190;
        lens.width = 300;
        lens.height = 180;
        lens.corner_radius = 90;
        return CHECK(vitrum_set_lens(engine, window, 0, &lens, 1));
    case 3:
        if (!CHECK(vitrum_liquid_init(&liquid, sizeof liquid)))
            return 0;
        liquid.has_corner_radii = 1;
        liquid.corner_radii[0] = 120; /* top left, then clockwise */
        liquid.corner_radii[1] = 16;
        liquid.corner_radii[2] = 120;
        liquid.corner_radii[3] = 16;
        return CHECK(vitrum_set_liquid(engine, window, &liquid));
    default:
        if (!CHECK(vitrum_effects_init(&effects, sizeof effects)))
            return 0;
        effects.film = 0.7f;
        effects.speed = 1;
        return CHECK(vitrum_set_effects(engine, window, &effects));
    }
}

static LRESULT CALLBACK window_proc(HWND window, UINT message, WPARAM wparam, LPARAM lparam)
{
    switch (message) {
    case WM_MOUSEMOVE: {
        /* Ask for WM_MOUSELEAVE, which Windows does not send by itself. */
        TRACKMOUSEEVENT track = {sizeof track, TME_LEAVE, 0, 0};
        track.hwndTrack = window;
        TrackMouseEvent(&track);
        if (!CHECK(vitrum_set_cursor(engine, window, (float)GET_X_LPARAM(lparam),
                                     (float)GET_Y_LPARAM(lparam))))
            PostQuitMessage(0);
        return 0;
    }
    case WM_MOUSELEAVE:
        if (!CHECK(vitrum_clear_cursor(engine, window)))
            PostQuitMessage(0);
        return 0;
    case WM_TIMER:
        if (wparam == END_TIMER || !next_step(window))
            PostQuitMessage(0);
        return 0;
    case WM_KEYDOWN:
        if (wparam == VK_ESCAPE)
            PostQuitMessage(0);
        return 0;
    case WM_CLOSE: /* only leave the loop: the engine goes before the window */
        PostQuitMessage(0);
        return 0;
    default:
        return DefWindowProcW(window, message, wparam, lparam);
    }
}

int main(int argc, char **argv)
{
    long seconds = 0; /* 0: run until closed */
    WNDCLASSW window_class = {0};
    HWND window;
    MSG message;

    if (argc != 1) {
        char *end = NULL;
        if (argc == 3 && strcmp(argv[1], "--seconds") == 0)
            seconds = strtol(argv[2], &end, 10);
        /* The upper limit keeps the milliseconds inside what a timer takes. */
        if (end == NULL || *end != '\0' || seconds < 1 || seconds > 2000000) {
            fprintf(stderr, "usage: glass [--seconds N], N from 1 to 2000000\n");
            return 2;
        }
    }
    if (vitrum_abi_version() != 1) {
        fprintf(stderr, "vitrum.dll has interface version %u, this program needs 1\n",
                (unsigned)vitrum_abi_version());
        return 1;
    }

    /* Without this Windows would stretch the window on a scaled screen. */
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

    window_class.lpfnWndProc = window_proc;
    window_class.hInstance = GetModuleHandleW(NULL);
    window_class.hCursor = LoadCursor(NULL, IDC_ARROW);
    window_class.lpszClassName = L"VitrumGlassExample";
    RegisterClassW(&window_class);
    /* WS_EX_NOREDIRECTIONBITMAP: the window has no picture of its own, only the glass. */
    window = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP, window_class.lpszClassName,
                             L"vitrum glass", WS_POPUP,
                             (GetSystemMetrics(SM_CXSCREEN) - WIDTH) / 2,
                             (GetSystemMetrics(SM_CYSCREEN) - HEIGHT) / 2, WIDTH, HEIGHT,
                             NULL, NULL, window_class.hInstance, NULL);
    if (window == NULL) {
        fprintf(stderr, "CreateWindowExW failed: error %lu\n", GetLastError());
        return 1;
    }

    if (CHECK(vitrum_engine_start(&engine))
        && CHECK(vitrum_attach(engine, window, vitrum_preset_name(0)))) {
        ShowWindow(window, SW_SHOW);
        if (!SetTimer(window, STEP_TIMER, 3000, NULL)
            || (seconds > 0 && !SetTimer(window, END_TIMER, (UINT)seconds * 1000, NULL))) {
            fprintf(stderr, "SetTimer failed: error %lu\n", GetLastError());
            exit_code = 1;
        } else {
            while (GetMessageW(&message, NULL, 0, 0) > 0) {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }

    vitrum_engine_free(engine);
    DestroyWindow(window);
    return exit_code;
}
