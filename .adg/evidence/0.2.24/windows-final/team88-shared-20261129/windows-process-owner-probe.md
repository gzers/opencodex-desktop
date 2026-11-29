# TEAM88 Windows 普通权限跨账户进程身份探针

证据记录于 2026-11-29T18:43:11Z（北京时间 2026-11-30）。待证伪判断是普通令牌能通过系统进程枚举读取已知跨账户 Node 的 SID。探针在 `15119` 的 session 2 执行。令牌为 Medium，Administrators 组仅用于拒绝。

## WTSEnumerateProcessesW

```powershell
$source = @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Security.Principal;
public static class OcxWtsOwnerProbe {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct ProcessInfo {
        public uint SessionId;
        public uint ProcessId;
        public IntPtr ProcessName;
        public IntPtr UserSid;
    }
    [DllImport("Wtsapi32.dll", ExactSpelling = true, SetLastError = true)]
    private static extern bool WTSEnumerateProcessesW(IntPtr server, uint reserved, uint version, out IntPtr buffer, out uint count);
    [DllImport("Wtsapi32.dll", ExactSpelling = true)]
    private static extern void WTSFreeMemory(IntPtr buffer);
    public static void Run(int[] ids) {
        IntPtr buffer;
        uint count;
        if (!WTSEnumerateProcessesW(IntPtr.Zero, 0, 1, out buffer, out count)) {
            Console.WriteLine("WTS win32=" + Marshal.GetLastWin32Error());
            return;
        }
        Console.WriteLine("WTS win32=0 count=" + count);
        try {
            var size = Marshal.SizeOf(typeof(ProcessInfo));
            foreach (var id in ids) {
                bool found = false;
                for (int i = 0; i < count; i++) {
                    var row = (ProcessInfo) Marshal.PtrToStructure(IntPtr.Add(buffer, i * size), typeof(ProcessInfo));
                    if (row.ProcessId != id) continue;
                    found = true;
                    var owner = row.UserSid == IntPtr.Zero ? "unavailable" : new SecurityIdentifier(row.UserSid).Value;
                    Console.WriteLine("pid=" + id + " session=" + row.SessionId + " image=" + Marshal.PtrToStringUni(row.ProcessName) + " sid=" + owner);
                    break;
                }
                if (!found) Console.WriteLine("pid=" + id + " omitted");
            }
        } finally { WTSFreeMemory(buffer); }
    }
}
'@
Add-Type -TypeDefinition $source
whoami /groups | Select-String 'S-1-16-|S-1-5-32-544'
[OcxWtsOwnerProbe]::Run(@(16088,20144,$PID))
```

```text
Mandatory Label\Medium Mandatory Level Label            S-1-16-8192
BUILTIN\Administrators                                 S-1-5-32-544
                                            Group used for deny only
WTS win32=0 count=714
pid=16088 session=2 image=node.exe sid=S-1-5-21-587408064-856152790-2583328096-1001
pid=20144 session=1 image=node.exe sid=unavailable
pid=106848 session=2 image=pwsh.exe sid=S-1-5-21-587408064-856152790-2583328096-1001
```

## Win32_Process.GetOwnerSid

```powershell
$ids = @(16088, 20144, $PID); foreach ($id in $ids) { $row = Get-CimInstance Win32_Process -Filter ('ProcessId=' + $id); if ($row) { $owner = Invoke-CimMethod -InputObject $row -MethodName GetOwnerSid; [pscustomobject]@{Pid=$id; Image=$row.Name; Session=$row.SessionId; ReturnValue=$owner.ReturnValue; Sid=$owner.Sid} | ConvertTo-Json -Compress } }
```

```json
{"Pid":16088,"Image":"node.exe","Session":2,"ReturnValue":0,"Sid":"S-1-5-21-587408064-856152790-2583328096-1001"}
{"Pid":20144,"Image":"node.exe","Session":1,"ReturnValue":2,"Sid":null}
{"Pid":122664,"Image":"pwsh.exe","Session":2,"ReturnValue":0,"Sid":"S-1-5-21-587408064-856152790-2583328096-1001"}
```

两个 PowerShell 工具调用均退出 0。跨账户对照的首个缺失是 WTS 进程项的 SID。CIM 也未返回 SID，方法返回 2。结果仅覆盖本机普通权限对照，产品首次 Status 继续引用 `marenben` 原始 r20。探针宿主已退出，未启动或停止产品及对照进程，未创建实机夹具。
