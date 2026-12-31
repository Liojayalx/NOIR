using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace NoirLaunch;

/// <summary>Finding apps, reading their icons and starting them. Call the lookups from an STA thread.</summary>
static class Shell
{
    /// <summary>What to launch for an entry, or null if the app is not on this PC.</summary>
    public static string? Locate(AppEntry app, Lazy<Dictionary<string, string>> installed)
    {
        if (app.Target is { Length: > 0 } raw)
        {
            var target = Catalog.Expand(raw);
            if (target.StartsWith("shell:", StringComparison.OrdinalIgnoreCase) || target.Contains("://")) return target;
            if (Catalog.Find(target) is [var first, ..]) return first;
        }
        foreach (var name in new[] { app.Name, app.Find }.OfType<string>())
        {
            foreach (var folder in new[] { Environment.SpecialFolder.DesktopDirectory, Environment.SpecialFolder.CommonDesktopDirectory })
                foreach (var ext in new[] { ".lnk", ".url" })
                    if (Path.Combine(Environment.GetFolderPath(folder), name + ext) is var path && File.Exists(path))
                        return path;
            if (installed.Value.TryGetValue(name, out var exact)) return exact;
            // "OBS Studio" is listed as "OBS Studio (64bit)", "Epic Games" as "Epic Games Launcher".
            var longer = installed.Value.Keys.Where(k => k.StartsWith(name + " ", StringComparison.OrdinalIgnoreCase)).MinBy(k => k.Length);
            if (longer != null) return installed.Value[longer];
        }
        return null;
    }

    /// <summary>The program behind a path, following shortcuts, and where its icon lives.</summary>
    public static (string? Exe, string Icon, int Index) Behind(string path)
    {
        if (!path.EndsWith(".lnk", StringComparison.OrdinalIgnoreCase)) return (path, path, 0);
        try
        {
            dynamic link = ((dynamic)Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell")!)!).CreateShortcut(path);
            string target = link.TargetPath, location = link.IconLocation; // "C:\file.ico,0"
            int comma = location.LastIndexOf(',');
            if (comma > 0 && Environment.ExpandEnvironmentVariables(location[..comma]) is var icon && File.Exists(icon))
                return (target, icon, int.TryParse(location[(comma + 1)..], out var n) ? n : 0);
            if (File.Exists(target)) return (target, target, 0);
        }
        catch (Exception e) { Debug.WriteLine(e); }
        return (null, path, 0);
    }

    /// <summary>
    /// The largest icon available. Read straight from the program's resources where possible, because the
    /// shortcut arrow and the UAC shield are drawn on top by Explorer and are not in there.
    /// </summary>
    public static ImageSource? Icon(string path, int index)
    {
        try
        {
            var ext = Path.GetExtension(path).ToLowerInvariant();
            if (ext is ".png" or ".jpg" or ".jpeg") return Freeze(new BitmapImage(new Uri(path)) { CacheOption = BitmapCacheOption.OnLoad });
            if (ext is ".exe" or ".dll" or ".ico")
            {
                var icons = new IntPtr[1];
                if (PrivateExtractIcons(path, index, 256, 256, icons, null, 1, 0) == 1 && icons[0] != 0)
                {
                    try { return Freeze(Imaging.CreateBitmapSourceFromHIcon(icons[0], Int32Rect.Empty, BitmapSizeOptions.FromEmptyOptions())); }
                    finally { DestroyIcon(icons[0]); }
                }
            }
            var id = typeof(IShellItemImageFactory).GUID;
            SHCreateItemFromParsingName(path, 0, ref id, out var item);
            item.GetImage(new SIZE { Width = 128, Height = 128 }, IconOnly, out var bitmap);
            try { return Freeze(Imaging.CreateBitmapSourceFromHBitmap(bitmap, 0, Int32Rect.Empty, BitmapSizeOptions.FromEmptyOptions())); }
            finally { DeleteObject(bitmap); }
        }
        catch (Exception e) // A broken icon must never cost the user the tile.
        {
            Debug.WriteLine(e);
            return null;
        }
    }

    static BitmapSource Freeze(BitmapSource b)
    {
        b.Freeze(); // Made on a worker thread, shown on the UI thread.
        return b;
    }

    /// <summary>Starts a target without blocking the caller. Throws if Windows refuses.</summary>
    public static Task Launch(string target, string? args, bool admin = false) => Task.Run(() =>
    {
        ProcessStartInfo start = target.EndsWith(".ps1", StringComparison.OrdinalIgnoreCase)
            ? new("powershell.exe", $"-NoProfile -ExecutionPolicy Bypass -File \"{target}\" {args}")
            : new(target, args ?? "");
        start.UseShellExecute = true; // Lets shortcuts, URLs, Store apps and UAC prompts work.
        if (admin) start.Verb = "runas";
        if (File.Exists(target)) start.WorkingDirectory = Path.GetDirectoryName(target);
        RefreshEnvironment();
        Process.Start(start)?.Dispose();
    });

    /// <summary>Takes over the environment variables Windows has now, as a program starts with those of the one that starts it.</summary>
    // shortcut: a variable that was deleted stays until NOIR restarts, compare with the last block if that matters.
    public static void RefreshEnvironment()
    {
        using var me = System.Security.Principal.WindowsIdentity.GetCurrent();
        if (!CreateEnvironmentBlock(out var block, me.Token, false)) return;
        for (var at = block; Marshal.PtrToStringUni(at) is { Length: > 0 } line; at += (line.Length + 1) * 2)
            if (line.IndexOf('=') is > 0 and var eq) // Names like "=C:" are a console's current folders.
                Environment.SetEnvironmentVariable(line[..eq], line[(eq + 1)..]);
        DestroyEnvironmentBlock(block);
    }

    /// <summary>The program and arguments in what was typed, if there is such a program, file or address. Anything can be typed, such as a
    /// name that is too long for Windows to look up.</summary>
    public static (string File, string? Args)? Program(string typed) => NoirSettings.Win.Try(() => Known(typed));

    static (string File, string? Args)? Known(string typed)
    {
        typed = Environment.ExpandEnvironmentVariables(typed.Trim());
        if (typed == "") return null;
        if (typed.Contains("://") || Path.IsPathRooted(typed) && Path.Exists(typed)) return (typed, null);
        var quoted = typed[0] == '"' && typed.IndexOf('"', 1) is > 0 and var end ? end : 0;
        var (file, args) = quoted > 0 ? (typed[1..quoted], typed[(quoted + 1)..].Trim())
            : typed.Split(' ', 2) is [var first, var rest] ? (first, rest.Trim()) : (typed, "");
        var name = Path.HasExtension(file) ? file : file + ".exe";
        bool known = Path.IsPathRooted(file) ? File.Exists(file) : file.IndexOfAny(['\\', '/', ':', '"']) < 0
            && (SearchPath(null, name, null, 0, null, 0) > 0 || Microsoft.Win32.Registry.GetValue($@"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{name}", "", null) != null);
        return known ? (file, args == "" ? null : args) : null;
    }

    /// <summary>Files and folders by name, from the index that Windows keeps. None while that is switched off.</summary>
    public static List<string> Files(string text)
    {
        var found = new List<string>();
        var words = System.Text.RegularExpressions.Regex.Matches(text, @"[\p{L}\p{N}]+").Select(m => $"\"{m.Value}*\"").ToList(); // Nothing that means something in a query.
        if (words.Count == 0) return found;
        try
        {
            dynamic index = Activator.CreateInstance(Type.GetTypeFromProgID("ADODB.Connection")!)!;
            index.Open("Provider=Search.CollatorDSO;Extended Properties='Application=Windows';");
            dynamic rows = index.Execute($"SELECT TOP 24 System.ItemPathDisplay FROM SystemIndex WHERE SCOPE='file:' AND CONTAINS(System.FileName, '{string.Join(" AND ", words)}') ORDER BY System.DateModified DESC");
            for (; !rows.EOF && found.Count < 8; rows.MoveNext()) // Shortcuts are among the apps.
                if (rows.Fields.Item(0).Value is string path && !path.EndsWith(".lnk", StringComparison.OrdinalIgnoreCase)) found.Add(path);
            index.Close();
        }
        catch (Exception e) { Debug.WriteLine(e); }
        return found;
    }

    public static string RecycleBinStatus()
    {
        var info = new SHQUERYRBINFO { Size = Marshal.SizeOf<SHQUERYRBINFO>() };
        if (SHQueryRecycleBin(null, ref info) != 0) return "";
        return info.Items == 0 ? "Empty" : info.Items == 1 ? "1 item" : $"{info.Items} items";
    }

    const int IconOnly = 4;

    [StructLayout(LayoutKind.Sequential)] struct SIZE { public int Width, Height; }
    [StructLayout(LayoutKind.Sequential)] struct SHQUERYRBINFO { public int Size; public long Bytes, Items; }

    [ComImport, Guid("bcc18b79-ba16-442f-80c4-8a59c30c463b"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IShellItemImageFactory { void GetImage(SIZE size, int flags, out IntPtr bitmap); }

    [DllImport("shell32.dll", CharSet = CharSet.Unicode, PreserveSig = false)]
    static extern void SHCreateItemFromParsingName(string path, IntPtr context, ref Guid id, out IShellItemImageFactory item);
    [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern int SHQueryRecycleBin(string? root, ref SHQUERYRBINFO info);
    [DllImport("user32.dll", CharSet = CharSet.Unicode, EntryPoint = "PrivateExtractIconsW")]
    static extern uint PrivateExtractIcons(string file, int index, int w, int h, IntPtr[] icons, uint[]? ids, uint count, uint flags);
    [DllImport("user32.dll")] static extern bool DestroyIcon(IntPtr icon);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, EntryPoint = "SearchPathW")]
    static extern int SearchPath(string? path, string file, string? extension, int size, char[]? found, IntPtr part);
    [DllImport("userenv.dll")] static extern bool CreateEnvironmentBlock(out IntPtr block, IntPtr token, bool inherit);
    [DllImport("userenv.dll")] static extern bool DestroyEnvironmentBlock(IntPtr block);
    [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr obj);
}
