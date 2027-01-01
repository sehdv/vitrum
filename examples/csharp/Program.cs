// Vitrum glass in a plain Win32 window. From the repository root:
//
//   cargo build --release -p vitrum-capi
//   dotnet run -c Release --project examples/csharp
//
// Add "-- --seconds 20" to close it by itself. Esc or Alt+F4 closes it too.

using System;
using System.Globalization;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using Vitrum;
using static Vitrum.NativeMethods;

internal static unsafe class Program
{
    // Not 1 or 2: other code may put a timer of its own on this window.
    const int StepTimer = 0x5601, QuitTimer = 0x5602;

    static int Main(string[] args)
    {
        uint seconds = 0; // 0: stay open
        // The upper limit keeps seconds * 1000 within what a Windows timer takes.
        if (args.Length != 0 && !(args.Length == 2 && args[0] == "--seconds"
            && uint.TryParse(args[1], NumberStyles.None, CultureInfo.InvariantCulture, out seconds)
            && seconds is >= 1 and <= 2_000_000))
        {
            Console.Error.WriteLine("usage: Glass [--seconds N]   (N from 1 to 2000000)");
            return 2;
        }

        try
        {
            Run(seconds);
            return 0;
        }
        catch (Exception error) // also a missing vitrum_capi.dll
        {
            Console.Error.WriteLine(error.Message);
            return 1;
        }
    }

    static void Run(uint seconds)
    {
        if (vitrum_abi_version() != 1)
            throw new InvalidOperationException("vitrum_capi.dll has another interface version");

        // Per monitor DPI awareness: Windows must not stretch the window.
        Win32.SetProcessDpiAwarenessContext(-4);
        float scale = Win32.GetDpiForSystem() / 96f;

        nint window = CreateGlassWindow(scale);
        try
        {
            VitrumEngine* engine;
            Check(vitrum_engine_start(&engine));
            try
            {
                fixed (byte* preset = "liquid\0"u8)
                    Check(vitrum_attach(engine, (void*)window, preset));
                Loop(engine, window, scale, seconds);
            }
            finally
            {
                vitrum_engine_free(engine); // before the window goes
            }
        }
        finally
        {
            Win32.DestroyWindow(window);
        }
    }

    static nint CreateGlassWindow(float scale)
    {
        fixed (char* name = "VitrumGlass")
        {
            var windowClass = new Win32.WindowClass
            {
                size = (uint)sizeof(Win32.WindowClass),
                procedure = &WindowProcedure,
                instance = Win32.GetModuleHandleW(0),
                cursor = Win32.LoadCursorW(0, 32512), // the arrow
                className = name,
            };
            if (Win32.RegisterClassExW(&windowClass) == 0)
                throw Win32Error("RegisterClassExW");

            int screenWidth = Win32.GetSystemMetrics(0), screenHeight = Win32.GetSystemMetrics(1);
            int width = Math.Min((int)(720 * scale), screenWidth);
            int height = Math.Min((int)(420 * scale), screenHeight);
            // The glass needs WS_EX_NOREDIRECTIONBITMAP (0x00200000): the window has no
            // picture of its own. Also topmost (0x8), a popup (0x80000000) and visible.
            nint window = Win32.CreateWindowExW(0x00200000 | 0x8, name, name, 0x80000000 | 0x10000000,
                (screenWidth - width) / 2, (screenHeight - height) / 2, width, height,
                0, 0, windowClass.instance, 0);
            return window != 0 ? window : throw Win32Error("CreateWindowExW");
        }
    }

    [UnmanagedCallersOnly]
    static nint WindowProcedure(nint window, uint message, nint wParam, nint lParam)
    {
        if (message == 0x0010) // WM_CLOSE: leave the loop, Run destroys the window
        {
            Win32.PostQuitMessage(0);
            return 0;
        }
        return Win32.DefWindowProcW(window, message, wParam, lParam);
    }

    static void Loop(VitrumEngine* engine, nint window, float scale, uint seconds)
    {
        if (Win32.SetTimer(window, StepTimer, 3000, 0) == 0
            || (seconds != 0 && Win32.SetTimer(window, QuitTimer, seconds * 1000, 0) == 0))
            throw Win32Error("SetTimer");

        int step = 0;
        Win32.Message message;
        int got;
        while ((got = Win32.GetMessageW(&message, 0, 0, 0)) != 0)
        {
            if (got == -1)
                throw Win32Error("GetMessageW");

            switch (message.id)
            {
                case 0x0100 when message.wParam == 0x1B: // Esc
                // WM_TIMER: this loop also sees those of other windows of the thread.
                case 0x0113 when message.window == window && message.wParam == (nint)QuitTimer:
                    return;
                case 0x0113 when message.window == window && message.wParam == (nint)StepTimer:
                    Step(engine, window, scale, step++);
                    break;
                case 0x0200: // mouse move: x and y are the two halves of lParam
                    Check(vitrum_set_cursor(engine, (void*)window,
                        (short)message.lParam, (short)(message.lParam >> 16)));
                    var leave = new Win32.TrackMouse
                    {
                        size = (uint)sizeof(Win32.TrackMouse),
                        flags = 2, // tell us when the pointer leaves
                        window = window,
                    };
                    Win32.TrackMouseEvent(&leave);
                    break;
                case 0x02A3: // the pointer left
                    Check(vitrum_clear_cursor(engine, (void*)window));
                    break;
            }
            Win32.DispatchMessageW(&message);
        }
    }

    static void Step(VitrumEngine* engine, nint window, float scale, int step)
    {
        void* hwnd = (void*)window;
        switch (step % 5)
        {
            case 0: // the next preset, without the extras of the last round
                Check(vitrum_set_lens(engine, hwnd, 0, null, 1));

                VitrumLiquid plain;
                Check(vitrum_liquid_init(&plain, (uint)sizeof(VitrumLiquid)));
                Check(vitrum_set_liquid(engine, hwnd, &plain));

                VitrumEffects none;
                Check(vitrum_effects_init(&none, (uint)sizeof(VitrumEffects)));
                Check(vitrum_set_effects(engine, hwnd, &none));

                byte* name = vitrum_preset_name((uint)(step / 5 + 1) % vitrum_preset_count());
                VitrumLook preset;
                Check(vitrum_look_preset(name, &preset, (uint)sizeof(VitrumLook)));
                Check(vitrum_set_look(engine, &preset, 1));
                Console.WriteLine("preset " + Marshal.PtrToStringUTF8((nint)name));
                break;

            case 1:
                VitrumLook look;
                Check(vitrum_look_init(&look, (uint)sizeof(VitrumLook)));
                look.frost = 0.8f; // the blur
                look.tint = 0.4f;
                look.has_tint_color = 1;
                look.tint_color[0] = 0.1f; // red, green, blue
                look.tint_color[1] = 0.4f;
                look.tint_color[2] = 0.8f;
                Check(vitrum_set_look(engine, &look, 1));
                Console.WriteLine("own look");
                break;

            case 2:
                VitrumLens lens;
                Check(vitrum_lens_init(&lens, (uint)sizeof(VitrumLens)));
                lens.x = 250 * scale; // pixels from the window's top left corner
                lens.y = 150 * scale;
                lens.width = 220 * scale;
                lens.height = 120 * scale;
                lens.corner_radius = 60 * scale;
                Check(vitrum_set_lens(engine, hwnd, 0, &lens, 1));
                Console.WriteLine("lens");
                break;

            case 3:
                VitrumLiquid liquid;
                Check(vitrum_liquid_init(&liquid, (uint)sizeof(VitrumLiquid)));
                liquid.has_corner_radii = 1;
                liquid.corner_radii[0] = 90 * scale; // top left, then clockwise
                liquid.corner_radii[1] = 20 * scale;
                liquid.corner_radii[2] = 90 * scale;
                liquid.corner_radii[3] = 20 * scale;
                Check(vitrum_set_liquid(engine, hwnd, &liquid));
                Console.WriteLine("liquid corners");
                break;

            case 4:
                VitrumEffects effects;
                Check(vitrum_effects_init(&effects, (uint)sizeof(VitrumEffects)));
                effects.film = 0.6f;
                effects.speed = 1;
                Check(vitrum_set_effects(engine, hwnd, &effects));
                Console.WriteLine("film effect");
                break;
        }
    }

    static void Check(VitrumResult result,
        [CallerArgumentExpression(nameof(result))] string call = "",
        [CallerLineNumber] int line = 0)
    {
        if (result != VitrumResult.Ok)
            throw new InvalidOperationException($"{result} from {call} at line {line}");
    }

    static InvalidOperationException Win32Error(string call) =>
        new($"{call} failed: {Marshal.GetLastPInvokeErrorMessage()}");
}

// The few Windows functions the example needs.
internal static unsafe class Win32
{
    [StructLayout(LayoutKind.Sequential)]
    public struct WindowClass
    {
        public uint size, style;
        public delegate* unmanaged<nint, uint, nint, nint, nint> procedure;
        public int classExtra, windowExtra;
        public nint instance, icon, cursor, background;
        public char* menuName, className;
        public nint smallIcon;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct Message
    {
        public nint window;
        public uint id;
        public nint wParam, lParam;
        public uint time;
        public int x, y;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct TrackMouse
    {
        public uint size, flags;
        public nint window;
        public uint hoverTime;
    }

    [DllImport("kernel32")] public static extern nint GetModuleHandleW(nint name);
    [DllImport("user32")] public static extern int SetProcessDpiAwarenessContext(nint context);
    [DllImport("user32")] public static extern uint GetDpiForSystem();
    [DllImport("user32")] public static extern int GetSystemMetrics(int index);
    [DllImport("user32")] public static extern nint LoadCursorW(nint instance, nint cursor);
    [DllImport("user32", SetLastError = true)] public static extern ushort RegisterClassExW(WindowClass* windowClass);
    [DllImport("user32", SetLastError = true)]
    public static extern nint CreateWindowExW(uint exStyle, char* className, char* title, uint style,
        int x, int y, int width, int height, nint parent, nint menu, nint instance, nint data);
    [DllImport("user32")] public static extern int DestroyWindow(nint window);
    [DllImport("user32")] public static extern nint DefWindowProcW(nint window, uint message, nint wParam, nint lParam);
    [DllImport("user32", SetLastError = true)] public static extern nint SetTimer(nint window, nint id, uint milliseconds, nint callback);
    [DllImport("user32", SetLastError = true)] public static extern int GetMessageW(Message* message, nint window, uint first, uint last);
    [DllImport("user32")] public static extern nint DispatchMessageW(Message* message);
    [DllImport("user32")] public static extern void PostQuitMessage(int exitCode);
    [DllImport("user32")] public static extern int TrackMouseEvent(TrackMouse* track);
}
