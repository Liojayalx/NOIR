using System.Runtime.InteropServices;
using System.Windows.Input;
using System.Windows.Interop;

namespace NoirLaunch;

/// <summary>One system-wide hotkey, written like "Alt+Space". Windows forgets it when the app exits.</summary>
sealed class Hotkey : IDisposable
{
    const int Id = 1, WM_HOTKEY = 0x0312;
    const uint NoRepeat = 0x4000;
    readonly HwndSource source;
    readonly Action pressed;

    /// <summary>False when the text is not a key combination or another app already owns it.</summary>
    public bool Registered { get; }

    public Hotkey(IntPtr window, string keys, Action pressed)
    {
        this.pressed = pressed;
        source = HwndSource.FromHwnd(window);
        source.AddHook(Hook);
        try
        {
            // ModifierKeys has the same values as the MOD_ constants RegisterHotKey expects.
            var g = (KeyGesture)new KeyGestureConverter().ConvertFromInvariantString(keys)!;
            Registered = RegisterHotKey(window, Id, (uint)g.Modifiers | NoRepeat, (uint)KeyInterop.VirtualKeyFromKey(g.Key));
        }
        catch (Exception e) when (e is ArgumentException or NotSupportedException or FormatException) { }
    }

    IntPtr Hook(IntPtr h, int msg, IntPtr w, IntPtr l, ref bool handled)
    {
        if (msg == WM_HOTKEY && w == Id)
        {
            handled = true;
            pressed();
        }
        return 0;
    }

    public void Dispose()
    {
        UnregisterHotKey(source.Handle, Id);
        source.RemoveHook(Hook);
    }

    [DllImport("user32.dll")] static extern bool RegisterHotKey(IntPtr window, int id, uint modifiers, uint key);
    [DllImport("user32.dll")] static extern bool UnregisterHotKey(IntPtr window, int id);
}
