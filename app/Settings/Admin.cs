using System.ComponentModel;
using System.Diagnostics;
using System.IO.Pipes;
using System.Text.Json;

namespace NoirSettings;

/// <summary>
/// PowerShell for the settings Windows only offers as cmdlets, with or without administrator rights.
/// For administrator work the app starts a second copy of itself, which shows the UAC prompt, does one thing and ends.
/// </summary>
static class Admin
{
    sealed record Task(string Script, string Secret);
    sealed record Answer(bool Ok, string Text);

    /// <summary>Runs a script as the user and returns what it printed. Throws with PowerShell's own message.</summary>
    public static string User(string script, string secret = "")
    {
        // Script and secret travel as variables, so neither shows up on a command line. A secret is $env:NOIR_SECRET.
        var start = new ProcessStartInfo("powershell.exe") { CreateNoWindow = true, RedirectStandardOutput = true, RedirectStandardError = true, StandardOutputEncoding = System.Text.Encoding.UTF8 };
        foreach (var a in new[] { "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", "Invoke-Expression $env:NOIR_SCRIPT" }) start.ArgumentList.Add(a);
        start.Environment["NOIR_SECRET"] = secret;
        start.Environment["NOIR_SCRIPT"] = $$"""
            [Console]::OutputEncoding = New-Object Text.UTF8Encoding $false
            $ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'
            function Native { $f, $a = $args; & $f @a | Out-Null; if ($LASTEXITCODE -notin 0, 3010) { throw "$f stopped with error $LASTEXITCODE" } }
            try { {{script}} } catch { [Console]::Error.Write($_.Exception.Message); exit 1 }
            """;
        using var p = Process.Start(start)!;
        var error = p.StandardError.ReadToEndAsync();
        var text = p.StandardOutput.ReadToEnd();
        p.WaitForExit();
        return p.ExitCode == 0 ? text.Trim() : throw new InvalidOperationException(error.Result.Trim() is { Length: > 0 } e ? e : "Windows refused the change.");
    }

    /// <summary>The objects a script returns.</summary>
    public static List<JsonElement> List(string script)
    {
        var json = User($"ConvertTo-Json -Compress -Depth 3 @({script})");
        return json == "" ? [] : [.. JsonDocument.Parse(json).RootElement.EnumerateArray()];
    }

    /// <summary>The same with administrator rights, after the UAC prompt.</summary>
    public static string Run(string script, string secret = "")
    {
        var name = "noir-" + Guid.NewGuid().ToString("N");
        using var pipe = new NamedPipeServerStream(name, PipeDirection.InOut, 1, PipeTransmissionMode.Byte, PipeOptions.Asynchronous);
        Process helper;
        try { helper = Process.Start(new ProcessStartInfo(Environment.ProcessPath!) { ArgumentList = { "--admin", name }, UseShellExecute = true, Verb = "runas" })!; }
        catch (Win32Exception e) when (e.NativeErrorCode == 1223) { throw new InvalidOperationException("Cancelled. Nothing was changed."); }
        using (helper)
        {
            if (!pipe.WaitForConnectionAsync().Wait(30_000)) throw new InvalidOperationException("The administrator helper did not start.");
            // A password may be on its way, so make sure who is listening.
            if (!GetNamedPipeClientProcessId(pipe.SafePipeHandle, out int who) || who != helper.Id) throw new InvalidOperationException("Another program answered in place of the helper.");
            using var write = new StreamWriter(pipe, leaveOpen: true) { AutoFlush = true };
            using var read = new StreamReader(pipe, leaveOpen: true);
            write.WriteLine(JsonSerializer.Serialize(new Task(script, secret)));
            var answer = JsonSerializer.Deserialize<Answer>(read.ReadLine() ?? throw new InvalidOperationException("The administrator helper stopped."))!;
            return answer.Ok ? answer.Text : throw new InvalidOperationException(answer.Text);
        }
    }

    /// <summary>What the second copy does.</summary>
    public static void Help(string name)
    {
        using var pipe = new NamedPipeClientStream(".", name, PipeDirection.InOut);
        pipe.Connect(15_000);
        using var read = new StreamReader(pipe, leaveOpen: true);
        using var write = new StreamWriter(pipe, leaveOpen: true) { AutoFlush = true };
        var task = JsonSerializer.Deserialize<Task>(read.ReadLine()!)!;
        Answer answer;
        try { answer = new(true, User(task.Script, task.Secret)); }
        catch (Exception e) { answer = new(false, e.Message); }
        write.WriteLine(JsonSerializer.Serialize(answer));
        pipe.WaitForPipeDrain();
    }

    /// <summary>Writes one machine-wide number.</summary>
    public static void Number(string key, string name, int value) =>
        Run($"Native reg.exe add {Logic.Quote("HKLM\\" + key)} /v {Logic.Quote(name)} /t REG_DWORD /d {value} /f");

    [System.Runtime.InteropServices.DllImport("kernel32.dll")] static extern bool GetNamedPipeClientProcessId(Microsoft.Win32.SafeHandles.SafePipeHandle pipe, out int process);
}
