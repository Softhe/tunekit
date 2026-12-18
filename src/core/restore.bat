@echo off
setlocal DisableDelayedExpansion
set "TUNEKIT_FILE=%~f0"
"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -Command "$ErrorActionPreference='Stop'; $lines=[IO.File]::ReadAllLines($env:TUNEKIT_FILE); $start=[Array]::IndexOf($lines,':restore'); $end=[Array]::IndexOf($lines,':data'); if($start -lt 0 -or $end -le $start){exit 1}; & ([scriptblock]::Create(($lines[($start+1)..($end-1)] -join [Environment]::NewLine)))"
exit /b %errorlevel%
:restore
function Bytes($hex) {
    $b = [byte[]]::new($hex.Length / 2)
    for ($i=0; $i -lt $b.Length; $i++) { $b[$i]=[Convert]::ToByte($hex.Substring(2*$i,2),16) }
    return ,$b
}
function Text($hex) { [Text.Encoding]::Unicode.GetString((Bytes $hex)) }
# Keep interactive Explorer launches open without blocking automated restores.
function Wait-ForExplorer {
    if ([Console]::IsInputRedirected -or [Console]::IsOutputRedirected) { return }
    try {
        $self = Get-CimInstance Win32_Process -Filter "ProcessId=$PID"
        $cmd = Get-CimInstance Win32_Process -Filter "ProcessId=$($self.ParentProcessId)"
        $launcher = Get-Process -Id $cmd.ParentProcessId
        if ($launcher.ProcessName -eq 'explorer' -and $cmd.CommandLine -match '\s/c\s') {
            [Console]::WriteLine('Press any key to close.')
            [void][Console]::ReadKey($true)
        }
    } catch { }
}
$principal = [Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent())
if (($lines -match '^LocalMachine\|') -and !$principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    [Console]::Error.WriteLine('Run this restore as administrator.')
    Wait-ForExplorer
    exit 1
}
$failed=0
$done=0
$absent=0
foreach ($line in ($lines | Select-Object -Skip ($end+1))) {
    $key=$null
    $base=$null
    try {
        $hive,$path,$name,$type,$data=$line.Split('|')
        $path=Text $path
        $name=Text $name
        $base=[Microsoft.Win32.RegistryKey]::OpenBaseKey($hive,'Registry64')
        if ($type -eq 'Delete') {
            $key=$base.OpenSubKey($path,$true)
            if (!$key -or $key.GetValueNames() -notcontains $name) { $absent++; continue }
            $key.DeleteValue($name)
        } else {
            $bytes=Bytes $data
            switch ($type) {
                'DWord' { $value=[BitConverter]::ToInt32($bytes,0) }
                'QWord' { $value=[BitConverter]::ToInt64($bytes,0) }
                'Binary' { $value=$bytes }
                'String' { $value=(Text $data).TrimEnd([char]0) }
                'ExpandString' { $value=(Text $data).TrimEnd([char]0) }
                default { throw 'Unsupported type' }
            }
            $key=$base.CreateSubKey($path)
            $key.SetValue($name,$value,$type)
        }
        $done++
    } catch {
        $failed++
        [Console]::Error.WriteLine("$path / $name - $_")
    } finally {
        if ($key) { $key.Dispose() }
        if ($base) { $base.Dispose() }
    }
}
Write-Host "Restored $done, already absent $absent, failed $failed"
Wait-ForExplorer
if ($failed) { exit 1 }
exit 0
:data
