param([int]$x1,[int]$y1,[int]$x2,[int]$y2,[string]$m='drag')
Add-Type -Namespace W -Name M -MemberDefinition '[DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y); [DllImport("user32.dll")] public static extern void mouse_event(uint f,uint x,uint y,uint d,System.UIntPtr e);'
$z=[UIntPtr]::Zero
[W.M]::SetCursorPos($x1,$y1) | Out-Null; [W.M]::mouse_event(1,0,0,0,$z); Start-Sleep -Milliseconds 400
if($m -ne 'drag'){ $n=1; if($m -eq 'dbl'){$n=2}; for($i=0;$i -lt $n;$i++){ [W.M]::mouse_event(2,0,0,0,$z); Start-Sleep -Milliseconds 40; [W.M]::mouse_event(4,0,0,0,$z); Start-Sleep -Milliseconds 80 }; exit 0 }
[W.M]::mouse_event(2,0,0,0,$z); Start-Sleep -Milliseconds 300
for($i=1;$i -le 25;$i++){ [W.M]::SetCursorPos([int]($x1+($x2-$x1)*$i/25),[int]($y1+($y2-$y1)*$i/25)) | Out-Null; [W.M]::mouse_event(1,0,0,0,$z); Start-Sleep -Milliseconds 50 }
Start-Sleep -Milliseconds 500; [W.M]::mouse_event(4,0,0,0,$z)
