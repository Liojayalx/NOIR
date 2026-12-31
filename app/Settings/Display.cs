using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Text;
using Microsoft.Win32;

namespace NoirSettings;

/// <summary>Monitors: resolution, scale, rotation, HDR, night light.</summary>
static class Display
{
    /// <summary>One monitor in use. Source and target are Windows' two ids for it: the picture and the screen.</summary>
    public sealed record Monitor(string Device, string Name, byte[] Source, byte[] Target);

    public static List<Monitor> All()
    {
        Check(GetDisplayConfigBufferSizes(2, out int paths, out int modes));
        var (path, mode) = (new byte[paths * 72], new byte[modes * 64]);
        Check(QueryDisplayConfig(2, ref paths, path, ref modes, mode, 0));
        return Enumerable.Range(0, paths).Select(i =>
        {
            byte[] source = path[(i * 72)..(i * 72 + 12)], target = path[(i * 72 + 20)..(i * 72 + 32)];
            var name = Text(Get(2, target, 420), 36, 128);
            return new Monitor(Text(Get(1, source, 84), 20, 64), name == "" ? "Built-in screen" : name, source, target);
        }).ToList();
    }

    // Requests are a type, a size, and the id, followed by what each type holds.
    static byte[] Request(int type, byte[] id, int size) => [.. BitConverter.GetBytes(type), .. BitConverter.GetBytes(size), .. id, .. new byte[size - 20]];
    static byte[] Get(int type, byte[] id, int size)
    {
        var r = Request(type, id, size);
        Check(DisplayConfigGetDeviceInfo(r));
        return r;
    }
    static void Set(int type, byte[] id, int value)
    {
        var r = Request(type, id, 24);
        BitConverter.GetBytes(value).CopyTo(r, 20);
        Check(DisplayConfigSetDeviceInfo(r));
    }
    static string Text(byte[] b, int at, int length) => Encoding.Unicode.GetString(b, at, length).Split('\0')[0];

    static readonly int[] Scales = [100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500];

    /// <summary>Windows counts scale in steps from the one it recommends.</summary>
    public static (List<string>, int)? Scale(Monitor m)
    {
        var r = Get(-3, m.Source, 32);
        int min = BitConverter.ToInt32(r, 20), now = BitConverter.ToInt32(r, 24), max = BitConverter.ToInt32(r, 28), best = -min;
        return (Scales.Take(best + max + 1).Select((s, i) => i == best ? $"{s}% (recommended)" : $"{s}%").ToList(), best + now);
    }
    public static void SetScale(Monitor m, int index) => Set(-4, m.Source, index + BitConverter.ToInt32(Get(-3, m.Source, 32), 20));

    public static bool? Hdr(Monitor m) => BitConverter.ToInt32(Get(9, m.Target, 32), 20) is var v && (v & 1) != 0 ? (v & 2) != 0 : null;
    public static void SetHdr(Monitor m, bool on) => Set(10, m.Target, on ? 1 : 0);

    // ---- Modes: DEVMODE as bytes, read at its documented offsets -------------------------------------------------------

    const int Turn = 84, Bits = 168, Width = 172, Height = 176, Rate = 184, Fields = 72, X = 76, Y = 80;
    static byte[]? Mode(string device, int index)
    {
        var m = new byte[220];
        BitConverter.GetBytes((short)220).CopyTo(m, 68);
        return EnumDisplaySettings(device, index, m) ? m : null;
    }
    static byte[] Now(string device) => Mode(device, -1) ?? throw new Win32Exception();
    static int At(byte[] m, int offset) => BitConverter.ToInt32(m, offset);
    static List<byte[]> Modes(string device)
    {
        var all = new List<byte[]>();
        for (int i = 0; Mode(device, i) is { } m; i++) if (At(m, Bits) == 32) all.Add(m);
        return all;
    }

    static List<(int W, int H)> Sizes(string device) => Modes(device).Select(m => (At(m, Width), At(m, Height))).Append((At(Now(device), Width), At(Now(device), Height))).Distinct().OrderByDescending(s => s).ToList();
    public static (List<string>, int)? Resolution(Monitor m)
    {
        var (all, now) = (Sizes(m.Device), Now(m.Device));
        return (all.Select(s => $"{s.W} × {s.H}").ToList(), all.IndexOf((At(now, Width), At(now, Height))));
    }
    public static void SetResolution(Monitor m, int index)
    {
        var (w, h) = Sizes(m.Device)[index];
        Change(m.Device, 0x180000, (Width, w), (Height, h));
    }

    static List<int> Rates(string device)
    {
        var now = Now(device);
        return Modes(device).Where(m => At(m, Width) == At(now, Width) && At(m, Height) == At(now, Height)).Select(m => At(m, Rate)).Append(At(now, Rate)).Distinct().OrderDescending().ToList();
    }
    public static (List<string>, int)? Refresh(Monitor m) => (Rates(m.Device).Select(r => r + " Hz").ToList(), Rates(m.Device).IndexOf(At(Now(m.Device), Rate)));
    public static void SetRefresh(Monitor m, int index) => Change(m.Device, 0x400000, (Rate, Rates(m.Device)[index]));

    public static (List<string>, int)? Rotation(Monitor m) => (["Landscape", "Portrait", "Landscape (flipped)", "Portrait (flipped)"], At(Now(m.Device), Turn));
    public static void SetRotation(Monitor m, int turn)
    {
        var now = Now(m.Device);
        bool swap = (At(now, Turn) + turn) % 2 != 0;
        Change(m.Device, 0x180080, (Turn, turn), (Width, At(now, swap ? Height : Width)), (Height, At(now, swap ? Width : Height)));
    }

    /// <summary>Tries a mode, and puts the old one back unless the user says it can stay.</summary>
    static void Change(string device, int fields, params (int Offset, int Value)[] values)
    {
        var (old, next) = (Now(device), Now(device));
        foreach (var (offset, value) in values.Append((Fields, fields))) BitConverter.GetBytes(value).CopyTo(next, offset);
        if (ChangeDisplaySettingsEx(device, next, 0, 2, 0) != 0) throw new InvalidOperationException("This screen does not support that.");
        ChangeDisplaySettingsEx(device, next, 0, 1, 0);
        if (!Ask.Keep()) ChangeDisplaySettingsEx(device, old, 0, 1, 0);
    }

    public static bool? IsMain(Monitor m) => At(Now(m.Device), X) == 0 && At(Now(m.Device), Y) == 0;
    /// <summary>The main screen is the one at 0,0, so every screen moves along.</summary>
    public static void MakeMain(Monitor m)
    {
        var (dx, dy) = (At(Now(m.Device), X), At(Now(m.Device), Y));
        foreach (var other in All().OrderBy(o => o.Device != m.Device))
        {
            var mode = Now(other.Device);
            foreach (var (offset, value) in new[] { (Fields, 0x20), (X, At(mode, X) - dx), (Y, At(mode, Y) - dy) }) BitConverter.GetBytes(value).CopyTo(mode, offset);
            ChangeDisplaySettingsEx(other.Device, mode, 0, other.Device == m.Device ? 0x10000011 : 0x10000001, 0); // Stored now, applied together below.
        }
        ChangeDisplaySettingsEx(null, null, 0, 0, 0);
    }

    static readonly int[] Layouts = [1, 2, 4, 8];
    public static (List<string>, int)? Layout()
    {
        Check(GetDisplayConfigBufferSizes(4, out int paths, out int modes));
        Check(QueryDisplayConfig(4, ref paths, new byte[paths * 72], ref modes, new byte[modes * 64], out int layout));
        return Array.IndexOf(Layouts, layout) is >= 0 and var i ? (["This screen only", "Duplicate", "Extend", "Second screen only"], i) : null;
    }
    public static void SetLayout(int index) => Check(SetDisplayConfig(0, 0, 0, 0, 0x80 | Layouts[index]));

    // ---- Night light ----------------------------------------------------------------------------------------------------

    const string Night = @"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\CloudStore\Store\DefaultAccount\Current\default$windows.data.bluelightreduction.bluelightreductionstate\windows.data.bluelightreduction.bluelightreductionstate";
    public static bool? NightLight() => Logic.NightLight(Registry.GetValue(Night, "Data", null) as byte[]);
    public static void SetNightLight(bool on) => Registry.SetValue(Night, "Data", Logic.NightLight((byte[])Registry.GetValue(Night, "Data", null)!, on), RegistryValueKind.Binary);

    static void Check(int error)
    {
        if (error != 0) throw new Win32Exception(error);
    }

    [DllImport("user32.dll")] static extern int GetDisplayConfigBufferSizes(int flags, out int paths, out int modes);
    [DllImport("user32.dll")] static extern int QueryDisplayConfig(int flags, ref int paths, [Out] byte[] path, ref int modes, [Out] byte[] mode, IntPtr layout);
    [DllImport("user32.dll")] static extern int QueryDisplayConfig(int flags, ref int paths, [Out] byte[] path, ref int modes, [Out] byte[] mode, out int layout);
    [DllImport("user32.dll")] static extern int SetDisplayConfig(int paths, IntPtr path, int modes, IntPtr mode, int flags);
    [DllImport("user32.dll")] static extern int DisplayConfigGetDeviceInfo([In, Out] byte[] request);
    [DllImport("user32.dll")] static extern int DisplayConfigSetDeviceInfo([In] byte[] request);
    [DllImport("user32.dll", CharSet = CharSet.Unicode, EntryPoint = "EnumDisplaySettingsW")] static extern bool EnumDisplaySettings(string device, int index, [In, Out] byte[] mode);
    [DllImport("user32.dll", CharSet = CharSet.Unicode, EntryPoint = "ChangeDisplaySettingsExW")] static extern int ChangeDisplaySettingsEx(string? device, byte[]? mode, IntPtr window, int flags, IntPtr extra);
}
