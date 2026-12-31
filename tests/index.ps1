# Temporary: what Windows Search does on this machine.
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class I {
  static ISearchCatalogManager C() { ISearchCatalogManager c; ((ISearchManager)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("7D096C5F-AC08-4F1F-BEB7-5C22C517CE39")))).GetCatalog("SystemIndex", out c); return c; }
  public static string Add(string u) { ISearchCrawlScopeManager s; C().GetCrawlScopeManager(out s); int a, b; s.IncludedInCrawlScope(u, out a); s.AddUserScopeRule(u, 1, 1, 1); s.SaveAll(); s.IncludedInCrawlScope(u, out b); return "included before " + a + ", after " + b; }
  public static string Now() { int st, why, n, a, b, c; var m = C(); m.GetCatalogStatus(out st, out why); m.NumberOfItems(out n); m.NumberOfItemsToIndex(out a, out b, out c); return "status " + st + " paused because " + why + ", items " + n + ", waiting " + a + " " + b + " " + c; }
}
[ComImport, Guid("AB310581-AC80-11D1-8DF3-00C04FB6EF69"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface ISearchManager { void A(); void B(); void C(); void D(); void E(); void F(); void G(); void GetCatalog([MarshalAs(UnmanagedType.LPWStr)] string name, out ISearchCatalogManager catalog); }
[ComImport, Guid("AB310581-AC80-11D1-8DF3-00C04FB6EF50"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface ISearchCatalogManager {
  void A(); void B(); void C(); void GetCatalogStatus(out int status, out int why); void E(); void Reindex(); void G(); void H(); void I(); void J(); void K(); void L(); void NumberOfItems(out int count);
  void NumberOfItemsToIndex(out int a, out int b, out int c); void M(); void N(); void O(); void P(); void Q(); void R(); void S(); void T(); void U(); void V(); void W(); void GetCrawlScopeManager(out ISearchCrawlScopeManager scope);
}
[ComImport, Guid("AB310581-AC80-11D1-8DF3-00C04FB6EF55"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface ISearchCrawlScopeManager { void A(); void B(); void C(); void D(); void E(); void AddUserScopeRule([MarshalAs(UnmanagedType.LPWStr)] string url, int include, int overrideChildren, int follow); void F1(); void F2(); void F(); void G(); void IncludedInCrawlScope([MarshalAs(UnmanagedType.LPWStr)] string url, out int yes); void I(); void J(); void SaveAll(); }
"@
function Ask($q) { try { $c = New-Object -ComObject ADODB.Connection; $c.Open("Provider=Search.CollatorDSO;Extended Properties='Application=Windows';"); $r = $c.Execute($q); $l = @(); while (-not $r.EOF) { $l += $r.Fields.Item(0).Value; $r.MoveNext() }; $c.Close(); "$($l.Count): $($l -join '; ')" } catch { "$_" } }
Get-Service WSearch | Format-List Name, Status, StartType | Out-String | Write-Output
Set-Service WSearch -StartupType Automatic; Start-Service WSearch; Start-Sleep 3
$d = "$env:USERPROFILE\Documents"; Set-Content "$d\Quarterly zebra plan.txt" "x"
Write-Output "$([I]::Now())"
Write-Output "with a backslash: $([I]::Add("file:///$d\"))"
$t = [Diagnostics.Stopwatch]::StartNew()
while ($t.Elapsed.TotalSeconds -lt 200) { Write-Output "$([int]$t.Elapsed.TotalSeconds) s: $([I]::Now()); by name $(Ask "SELECT TOP 8 System.ItemPathDisplay FROM SystemIndex WHERE SCOPE='file:' AND CONTAINS(System.FileName, '`"zebra*`" AND `"quar*`"')")"; if ($t.Elapsed.TotalSeconds -gt 90 -and -not $again) { $again = $true; Restart-Service WSearch; Write-Output "started again" }; Start-Sleep 14 }
Write-Output "any: $(Ask "SELECT TOP 5 System.ItemPathDisplay FROM SystemIndex WHERE SCOPE='file:'")"
Get-WinEvent -FilterHashtable @{ LogName = "Application"; ProviderName = "Microsoft-Windows-Search", "Windows Search Service" } -MaxEvents 12 -ErrorAction Ignore | ForEach-Object { "$($_.TimeCreated) $($_.Id) $($_.Message -replace '\s+', ' ')" } | ForEach-Object { $_.Substring(0, [math]::Min(300, $_.Length)) }
