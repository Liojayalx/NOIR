using System.Runtime.InteropServices;

namespace NoirSettings;

/// <summary>Speakers and microphones. Flow 0 is sound going out, 1 is sound coming in.</summary>
static class Sound
{
    static IMMDeviceEnumerator Devices() => (IMMDeviceEnumerator)Activator.CreateInstance(Type.GetTypeFromCLSID(new("BCDE0395-E52F-467C-8E3D-C4579291692E"))!)!;

    static IAudioEndpointVolume Current(int flow)
    {
        Devices().GetDefaultAudioEndpoint(flow, 1, out var device);
        var id = typeof(IAudioEndpointVolume).GUID;
        device.Activate(ref id, 23, 0, out var volume);
        return (IAudioEndpointVolume)volume;
    }

    public static int? Volume(int flow)
    {
        Current(flow).GetMasterVolumeLevelScalar(out float v);
        return (int)Math.Round(v * 100);
    }
    public static void SetVolume(int flow, int v) => Current(flow).SetMasterVolumeLevelScalar(v / 100f, 0);
    public static bool? Muted(int flow)
    {
        Current(flow).GetMute(out int m);
        return m != 0;
    }
    public static void SetMuted(int flow, bool m) => Current(flow).SetMute(m ? 1 : 0, 0);

    static List<(string Id, string Name)> All(int flow)
    {
        Devices().EnumAudioEndpoints(flow, 1, out var list);
        list.GetCount(out int count);
        return Enumerable.Range(0, count).Select(i =>
        {
            list.Item(i, out var d);
            d.GetId(out var id);
            d.OpenPropertyStore(0, out var store);
            var key = new PROPERTYKEY { Group = new("a45c254e-df1c-4efd-8020-67d146a850e0"), Id = 14 };
            store.GetValue(ref key, out var name);
            return (id, Marshal.PtrToStringUni(name.Text) ?? "Unknown device");
        }).ToList();
    }

    public static (List<string>, int)? Device(int flow)
    {
        var all = All(flow);
        if (all.Count == 0) return null;
        Devices().GetDefaultAudioEndpoint(flow, 1, out var now);
        now.GetId(out var id);
        return (all.Select(d => d.Name).ToList(), all.FindIndex(d => d.Id == id));
    }
    public static void SetDevice(int flow, int index)
    {
        // Not documented, but the same since Windows 7 and what every sound switcher uses.
        var policy = (IPolicyConfig)Activator.CreateInstance(Type.GetTypeFromCLSID(new("870af99c-171d-4f9e-af0d-e63df40c2bc9"))!)!;
        for (int role = 0; role < 3; role++) policy.SetDefaultEndpoint(All(flow)[index].Id, role);
    }

    [StructLayout(LayoutKind.Sequential)] struct PROPERTYKEY { public Guid Group; public int Id; }
    [StructLayout(LayoutKind.Explicit, Size = 24)] struct PROPVARIANT { [FieldOffset(8)] public IntPtr Text; }

    [ComImport, Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IMMDeviceEnumerator { void EnumAudioEndpoints(int flow, int state, out IMMDeviceCollection list); void GetDefaultAudioEndpoint(int flow, int role, out IMMDevice device); }
    [ComImport, Guid("0BD7A1BE-7A1A-44DB-8397-CC5392387B5E"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IMMDeviceCollection { void GetCount(out int count); void Item(int index, out IMMDevice device); }
    [ComImport, Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IMMDevice
    {
        void Activate(ref Guid id, int context, IntPtr options, [MarshalAs(UnmanagedType.IUnknown)] out object result);
        void OpenPropertyStore(int access, out IPropertyStore store);
        void GetId([MarshalAs(UnmanagedType.LPWStr)] out string id);
    }
    [ComImport, Guid("886d8eeb-8cf2-4446-8d02-cdba1dbdcf99"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IPropertyStore { void GetCount(out int count); void GetAt(int index, out PROPERTYKEY key); void GetValue(ref PROPERTYKEY key, out PROPVARIANT value); }
    [ComImport, Guid("5CDF2C82-841E-4546-9722-0CF74078229A"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IAudioEndpointVolume
    {
        void A(); void B(); void C(); void D();
        void SetMasterVolumeLevelScalar(float level, IntPtr context);
        void E();
        void GetMasterVolumeLevelScalar(out float level);
        void F(); void G(); void H(); void I();
        void SetMute(int mute, IntPtr context);
        void GetMute(out int mute);
    }
    [ComImport, Guid("f8679f50-850a-41cf-9c72-430f290290c8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IPolicyConfig { void A(); void B(); void C(); void D(); void E(); void F(); void G(); void H(); void I(); void J(); void SetDefaultEndpoint([MarshalAs(UnmanagedType.LPWStr)] string id, int role); }
}
