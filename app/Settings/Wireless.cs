using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Windows;
using Windows.Devices.Bluetooth;
using Windows.Devices.Enumeration;
using Windows.Devices.Radios;
using Windows.Devices.WiFi;
using Windows.Networking.Connectivity;
using Windows.Networking.NetworkOperators;
using Windows.Security.Credentials;

namespace NoirSettings;

/// <summary>Bluetooth pairing, Wi-Fi networks, the hotspot, and VPN.</summary>
static class Wireless
{
    // ---- Bluetooth ----------------------------------------------------------------------------------------------------

    /// <summary>Devices that are paired, or ones nearby that could be. Looking for new ones takes Windows up to half a minute.</summary>
    public static List<DeviceInformation> Bluetooth(bool paired) =>
        new[] { BluetoothDevice.GetDeviceSelectorFromPairingState(paired), BluetoothLEDevice.GetDeviceSelectorFromPairingState(paired) }
            .Select(s => DeviceInformation.FindAllAsync(s).AsTask()).ToList().SelectMany(t => t.Result).Where(d => d.Name != "").DistinctBy(d => d.Name).OrderBy(d => d.Name).ToList();

    public static void Pair(DeviceInformation device)
    {
        var custom = device.Pairing.Custom;
        custom.PairingRequested += (_, a) => Application.Current.Dispatcher.Invoke(() =>
        {
            switch (a.PairingKind)
            {
                case DevicePairingKinds.DisplayPin:
                    a.Accept(); // The device waits for the code, so the pairing goes on while it is shown.
                    Application.Current.Dispatcher.BeginInvoke(() => Ask.Sure("Type this code on the device", $"{device.Name}\n\n{a.Pin}", "Done"));
                    break;
                case DevicePairingKinds.ConfirmPinMatch:
                    if (Ask.Sure("Does the device show this code?", $"{device.Name}\n\n{a.Pin}", "Yes, pair")) a.Accept();
                    break;
                case DevicePairingKinds.ProvidePin:
                    if (Ask.Form("Enter the code of the device", device.Name, "Pair", new Field("Code")) is [{ Length: > 0 } pin]) a.Accept(pin);
                    break;
                default: a.Accept(); break;
            }
        });
        var result = custom.PairAsync(DevicePairingKinds.ConfirmOnly | DevicePairingKinds.DisplayPin | DevicePairingKinds.ConfirmPinMatch | DevicePairingKinds.ProvidePin).AsTask().Result;
        if (result.Status is not (DevicePairingResultStatus.Paired or DevicePairingResultStatus.AlreadyPaired)) throw new InvalidOperationException($"Could not pair with {device.Name}: {result.Status}");
    }

    public static void Unpair(DeviceInformation device)
    {
        var result = device.Pairing.UnpairAsync().AsTask().Result;
        if (result.Status is not (DeviceUnpairingResultStatus.Unpaired or DeviceUnpairingResultStatus.AlreadyUnpaired)) throw new InvalidOperationException($"Could not remove {device.Name}: {result.Status}");
    }

    // ---- Airplane mode ----------------------------------------------------------------------------------------------------

    static List<Radio> Radios() => [.. Radio.GetRadiosAsync().AsTask().Result];
    public static bool? Airplane() => Radios() is { Count: > 0 } all ? all.All(r => r.State != RadioState.On) : null;
    public static void SetAirplane(bool on)
    {
        if (Radio.RequestAccessAsync().AsTask().Result != RadioAccessStatus.Allowed) throw new InvalidOperationException("Windows does not let apps control this. Check Privacy > Radios.");
        foreach (var r in Radios()) r.SetStateAsync(on ? RadioState.Off : RadioState.On).AsTask().Wait();
        Thread.Sleep(300);
    }

    // ---- Wi-Fi --------------------------------------------------------------------------------------------------------------

    static WiFiAdapter Adapter()
    {
        if (WiFiAdapter.RequestAccessAsync().AsTask().Result != WiFiAccessStatus.Allowed) throw new InvalidOperationException("Windows does not let apps see Wi-Fi networks. Check Privacy > Location.");
        return WiFiAdapter.FindAllAdaptersAsync().AsTask().Result.FirstOrDefault() ?? throw new InvalidOperationException("This PC has no Wi-Fi adapter.");
    }

    public static (List<WiFiAvailableNetwork> Networks, string Connected) Nearby()
    {
        var adapter = Adapter();
        adapter.ScanAsync().AsTask().Wait();
        var now = adapter.NetworkAdapter.GetConnectedProfileAsync().AsTask().Result?.WlanConnectionProfileDetails?.GetConnectedSsid() ?? "";
        return (adapter.NetworkReport.AvailableNetworks.Where(n => n.Ssid != "").OrderByDescending(n => n.NetworkRssiInDecibelMilliwatts).DistinctBy(n => n.Ssid).OrderByDescending(n => n.Ssid == now).ToList(), now);
    }

    public static bool Open(WiFiAvailableNetwork n) => n.SecuritySettings.NetworkAuthenticationType is NetworkAuthenticationType.Open80211 && n.SecuritySettings.NetworkEncryptionType == NetworkEncryptionType.None;

    public static void Connect(string ssid, string password)
    {
        var adapter = Adapter();
        var network = adapter.NetworkReport.AvailableNetworks.Where(n => n.Ssid == ssid).MaxBy(n => n.NetworkRssiInDecibelMilliwatts);
        bool hidden = network == null;
        network ??= adapter.NetworkReport.AvailableNetworks.FirstOrDefault(n => n.Ssid == "") ?? throw new InvalidOperationException($"{ssid} is not in range.");
        var key = new PasswordCredential();
        if (password != "") key.Password = password;
        var result = (hidden ? adapter.ConnectAsync(network, WiFiReconnectionKind.Automatic, key, ssid) : adapter.ConnectAsync(network, WiFiReconnectionKind.Automatic, key)).AsTask().Result;
        if (result.ConnectionStatus != WiFiConnectionStatus.Success)
            throw new InvalidOperationException(result.ConnectionStatus == WiFiConnectionStatus.InvalidCredential ? "The password is wrong." : $"Could not connect: {result.ConnectionStatus}");
    }
    public static void ConnectSaved(string name) => Win.Tool("netsh.exe", "wlan", "connect", "name=" + name);
    public static void Disconnect() => Adapter().Disconnect();

    /// <summary>Networks Windows remembers.</summary>
    public static List<string> Saved() => WithWlan((handle, id) =>
    {
        var names = new List<string>();
        if (WlanGetProfileList(handle, ref id, 0, out var list) != 0) return names;
        for (int i = 0; i < Marshal.ReadInt32(list); i++) names.Add(Marshal.PtrToStringUni(list + 8 + i * 516)!); // 256 characters and flags each.
        WlanFreeMemory(list);
        return names;
    });
    public static void Forget(string name) => WithWlan((handle, id) => WlanDeleteProfile(handle, ref id, name, 0) is var e and not 0 ? throw new System.ComponentModel.Win32Exception(e) : 0);

    static T WithWlan<T>(Func<IntPtr, Guid, T> work)
    {
        if (WlanOpenHandle(2, 0, out _, out var handle) is var e and not 0) throw new System.ComponentModel.Win32Exception(e);
        try { return work(handle, Adapter().NetworkAdapter.NetworkAdapterId); }
        finally { WlanCloseHandle(handle, 0); }
    }

    /// <summary>Null unless connected by Wi-Fi: other connections keep this where only Windows itself may write.</summary>
    public static bool? Metered() => NetworkInformation.GetInternetConnectionProfile() is { IsWlanConnectionProfile: true } p ? p.GetConnectionCost().NetworkCostType != NetworkCostType.Unrestricted : null;
    public static void SetMetered(bool on) =>
        Win.Tool("netsh.exe", "wlan", "set", "profileparameter", "name=" + NetworkInformation.GetInternetConnectionProfile().ProfileName, "cost=" + (on ? "Fixed" : "Unrestricted"));

    // ---- Data usage -----------------------------------------------------------------------------------------------------------

    static readonly NetworkUsageStates Any = new() { Roaming = TriStates.DoNotCare, Shared = TriStates.DoNotCare };
    public static List<(string Name, long Bytes)> Usage() => NetworkInformation.GetConnectionProfiles().Select(p => (p.ProfileName,
        (long)p.GetNetworkUsageAsync(DateTimeOffset.Now.AddDays(-30), DateTimeOffset.Now, DataUsageGranularity.Total, Any).AsTask().Result.Aggregate(0UL, (sum, u) => sum + u.BytesReceived + u.BytesSent))).Where(p => p.Item2 > 0).ToList();
    public static List<(string Name, long Bytes)> AppUsage() => NetworkInformation.GetConnectionProfiles()
        .SelectMany(p => p.GetAttributedNetworkUsageAsync(DateTimeOffset.Now.AddDays(-30), DateTimeOffset.Now, Any).AsTask().Result)
        .GroupBy(u => u.AttributionName is { Length: > 0 } n ? n : Path.GetFileName(u.AttributionId)).Select(g => (g.Key, (long)g.Aggregate(0UL, (sum, u) => sum + u.BytesReceived + u.BytesSent)))
        .Where(a => a.Item2 > 0).OrderByDescending(a => a.Item2).Take(40).ToList();

    // ---- Hotspot ----------------------------------------------------------------------------------------------------------------

    static NetworkOperatorTetheringManager Hotspot() => NetworkOperatorTetheringManager.CreateFromConnectionProfile(NetworkInformation.GetInternetConnectionProfile() ?? throw new InvalidOperationException("No connection to share."));
    public static (string Name, string Password) HotspotAccess() => Hotspot().GetCurrentAccessPointConfiguration() is var c ? (c.Ssid, c.Passphrase) : default;
    public static void SetHotspotAccess(string name, string password)
    {
        var manager = Hotspot();
        var c = manager.GetCurrentAccessPointConfiguration();
        (c.Ssid, c.Passphrase) = (name, password);
        manager.ConfigureAccessPointAsync(c).AsTask().Wait();
    }

    // ---- VPN --------------------------------------------------------------------------------------------------------------------

    public static void Dial(string name, string user, string password)
    {
        var p = new RASDIALPARAMS { Size = Marshal.SizeOf<RASDIALPARAMS>(), Entry = name, User = user, Password = password, Phone = "", Callback = "", Domain = "" };
        int error = RasDial(0, null, ref p, 0, 0, out var connection);
        if (error == 0) return;
        if (connection != 0) RasHangUp(connection);
        var text = new char[512];
        RasGetErrorString(error, text, text.Length);
        throw new InvalidOperationException(new string(text).Split('\0')[0] is { Length: > 0 } t ? t : $"Error {error}");
    }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode, Pack = 4)]
    struct RASDIALPARAMS
    {
        public int Size;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 257)] public string Entry;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 129)] public string Phone;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 129)] public string Callback;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 257)] public string User;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 257)] public string Password;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 16)] public string Domain;
        public int SubEntry;
        public IntPtr CallbackId;
        public int Interface;
    }
    [DllImport("rasapi32.dll", CharSet = CharSet.Unicode, EntryPoint = "RasDialW")] static extern int RasDial(IntPtr extensions, string? book, ref RASDIALPARAMS p, int kind, IntPtr notify, out IntPtr connection);
    [DllImport("rasapi32.dll", EntryPoint = "RasHangUpW")] static extern int RasHangUp(IntPtr connection);
    [DllImport("rasapi32.dll", CharSet = CharSet.Unicode, EntryPoint = "RasGetErrorStringW")] static extern int RasGetErrorString(int error, [Out] char[] text, int size);
    [DllImport("wlanapi.dll")] static extern int WlanOpenHandle(int version, IntPtr reserved, out int got, out IntPtr handle);
    [DllImport("wlanapi.dll")] static extern int WlanCloseHandle(IntPtr handle, IntPtr reserved);
    [DllImport("wlanapi.dll")] static extern int WlanGetProfileList(IntPtr handle, ref Guid adapter, IntPtr reserved, out IntPtr list);
    [DllImport("wlanapi.dll", CharSet = CharSet.Unicode)] static extern int WlanDeleteProfile(IntPtr handle, ref Guid adapter, string name, IntPtr reserved);
    [DllImport("wlanapi.dll")] static extern void WlanFreeMemory(IntPtr memory);
}
