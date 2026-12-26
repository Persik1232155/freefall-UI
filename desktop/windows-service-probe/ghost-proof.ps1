param([Parameter(Mandatory=$true)][int]$TargetPid,[Parameter(Mandatory=$true)][string]$Root)
$ErrorActionPreference='Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:FREEFALL_CI_LOOPBACK_GUARD -ne '1') { throw 'Synthetic Windows CI fixture only' }
$stage=Join-Path $Root 'ghost-stage'
function Stage([string]$name) {[IO.File]::WriteAllText($stage,$name)}
Stage 'launched'
Add-Type -AssemblyName System.Drawing
Stage 'drawing-loaded'
Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Text;
using System.Drawing;
using System.Collections.Generic;
public static class GhostFixture {
 [StructLayout(LayoutKind.Sequential)] public struct Point {public int X,Y;}
 [StructLayout(LayoutKind.Sequential)] public struct Rect {public int L,T,R,B;}
 public delegate bool EnumProc(IntPtr h,IntPtr data);
 [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
 [DllImport("user32.dll")] public static extern IntPtr GetThreadDpiAwarenessContext();
 [StructLayout(LayoutKind.Sequential)] public struct GuiInfo {public uint cbSize,flags;public IntPtr active,focus,capture,menuOwner,moveSize,caret;public Rect caretRect;}
 [DllImport("user32.dll")] public static extern bool GetGUIThreadInfo(uint threadId,ref GuiInfo info);
 [DllImport("user32.dll")] public static extern IntPtr GetDC(IntPtr h);
 [DllImport("user32.dll")] public static extern int ReleaseDC(IntPtr h,IntPtr dc);
 [DllImport("gdi32.dll",SetLastError=true)] public static extern bool BitBlt(IntPtr dst,int x,int y,int w,int h,IntPtr src,int sx,int sy,uint rop);
 [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb,IntPtr p);
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint id);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h,StringBuilder text,int n);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h,out Rect r);
 [DllImport("user32.dll")] public static extern bool GetCursorPos(out Point p);
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(Point p);
 [DllImport("user32.dll")] public static extern IntPtr GetAncestor(IntPtr h,uint flags);
 [DllImport("user32.dll",EntryPoint="GetWindowLongW")] public static extern int GetWindowLong(IntPtr h,int index);
 public static IntPtr[] FindAll(int pid,bool visibleOnly) {
  var found=new List<IntPtr>(); EnumWindows((h,p)=>{uint id;GetWindowThreadProcessId(h,out id);if(id==pid&&(!visibleOnly||IsWindowVisible(h))){var t=new StringBuilder(128);GetWindowText(h,t,t.Capacity);if(t.ToString()=="Freefall virtual cursor")found.Add(h);}return true;},IntPtr.Zero);return found.ToArray();
 }
 public static IntPtr[] Find(int pid){return FindAll(pid,true);}
 public static string SurfaceKind(Point p,int pid){var h=GetAncestor(WindowFromPoint(p),2);uint owner;GetWindowThreadProcessId(h,out owner);var t=new StringBuilder(128);GetWindowText(h,t,t.Capacity);return owner!=pid?"different-pid":t.ToString()=="Freefall synthetic paint surface"?"expected":t.ToString()=="Synthetic paint surface"?"document-title":"other-owned-title";}
 public static bool OwnedSurface(Point p,int pid){var k=SurfaceKind(p,pid);return k=="expected"||k=="document-title";}
 public static IntPtr[] Surfaces(int pid){var found=new List<IntPtr>();EnumWindows((h,p)=>{uint id;GetWindowThreadProcessId(h,out id);if(id==pid&&IsWindowVisible(h)){var t=new StringBuilder(128);GetWindowText(h,t,t.Capacity);if(t.ToString()=="Freefall synthetic paint surface"||t.ToString()=="Synthetic paint surface")found.Add(h);}return true;},IntPtr.Zero);return found.ToArray();}
 public static string GeometryKind(IntPtr ghost,IntPtr surface,int pid){
  Rect r,s;if(!GetWindowRect(ghost,out r)||!GetWindowRect(surface,out s))return "rect-unavailable";
  if(r.L<s.L||r.T<s.T||r.R>s.R||r.B>s.B||r.R-r.L<24||r.B-r.T<24)return "not-contained";
  var p=new Point{X=r.L+12,Y=r.T+12};if(GetAncestor(GetForegroundWindow(),2)!=surface)return "not-foreground";
  if(GetAncestor(WindowFromPoint(p),2)!=surface)return "point-not-surface";
  uint actual;GetWindowThreadProcessId(surface,out actual);return actual==pid?"exact-owned":"different-pid";
 }
 public static bool OldRejected(Rect r) {
  using(var b=new Bitmap(r.R-r.L,r.B-r.T))using(var g=Graphics.FromImage(b)){try{g.CopyFromScreen(r.L,r.T,0,0,b.Size,CopyPixelOperation.SourceCopy|CopyPixelOperation.CaptureBlt);return false;}catch(System.ComponentModel.InvalidEnumArgumentException){return true;}}
 }
 public static IntPtr FocusBaseline=IntPtr.Zero;
 public static bool FocusKnown=false;
 public static GuiInfo Gui(){var g=new GuiInfo{cbSize=(uint)Marshal.SizeOf(typeof(GuiInfo))};if(!GetGUIThreadInfo(0,ref g))throw new System.ComponentModel.Win32Exception();return g;}
 public static void SetFocusBaseline(IntPtr surface){var g=Gui();if(GetAncestor(GetForegroundWindow(),2)!=surface||GetAncestor(g.active,2)!=surface)throw new InvalidOperationException("Native foreground baseline not exact");if(g.focus!=IntPtr.Zero&&GetAncestor(g.focus,2)!=surface)throw new InvalidOperationException("Native focused control outside synthetic surface");FocusBaseline=g.focus;FocusKnown=true;}
 public static string FocusKind(IntPtr ghost,IntPtr surface){var g=Gui();var foreground=GetAncestor(GetForegroundWindow(),2);if(foreground==ghost||GetAncestor(g.active,2)==ghost||(g.focus!=IntPtr.Zero&&GetAncestor(g.focus,2)==ghost))return "ghost";if(foreground==surface&&GetAncestor(g.active,2)==surface&&FocusKnown&&g.focus==FocusBaseline)return "stable";return "other";}
 public static int ExactBand=0,TransparentCorners=0,AfterEqual=0,HiddenBaseline=0,OpaqueSamples=0;
 public static string BaselineReason="capture-failed";
 static Rect Recorded;static int[] Corners=null;
 static Bitmap Read(Rect r,bool composite){
  int w=r.R-r.L,h=r.B-r.T;if(w<24||h<24||w>128||h>128)throw new ArgumentException();
  var b=new Bitmap(w,h);
  try{using(var g=Graphics.FromImage(b)){if(!composite)g.CopyFromScreen(r.L,r.T,0,0,b.Size,CopyPixelOperation.SourceCopy);
  else{var src=GetDC(IntPtr.Zero);if(src==IntPtr.Zero)throw new System.ComponentModel.Win32Exception();
  try{var dst=g.GetHdc();try{if(!BitBlt(dst,0,0,w,h,src,r.L,r.T,0x40CC0020u))throw new System.ComponentModel.Win32Exception();}finally{g.ReleaseHdc(dst);}}finally{ReleaseDC(IntPtr.Zero,src);}}}return b;}catch{b.Dispose();throw;}
 }
 static int[] Edges(Bitmap b){int w=b.Width,h=b.Height;return new[]{b.GetPixel(1,1).ToArgb(),b.GetPixel(w-2,1).ToArgb(),b.GetPixel(1,h-2).ToArgb(),b.GetPixel(w-2,h-2).ToArgb()};}
 static bool Same(int[] a,int[] b){for(int i=0;i<4;i++)if(a[i]!=b[i])return false;return true;}
 static bool SameRect(Rect a,Rect b){return a.L==b.L&&a.T==b.T&&a.R==b.R&&a.B==b.B;}
 public static void Baseline(Rect r){
  using(var a=Read(r,true))using(var b=Read(r,false)){
   var c=Edges(a);if(!Same(c,Edges(b))){BaselineReason="capture-mismatch";throw new InvalidOperationException("Independent hidden desktop captures differ.");}
   var first=Color.FromArgb(c[0]);if(first.R<180||first.G>90||first.B<100){BaselineReason=first.R>245&&first.G>245&&first.B>245?"white":first.R<10&&first.G<10&&first.B<10?"black":"unexpected-color";throw new InvalidOperationException("Synthetic magenta background not attested.");}
   foreach(var x in c)if(x!=c[0]){BaselineReason="nonuniform";throw new InvalidOperationException("Synthetic region not uniform.");}
   Recorded=r;Corners=c;HiddenBaseline++;
  }
 }
 public static void After(Rect r){if(!SameRect(r,Recorded))throw new InvalidOperationException("Hidden geometry changed.");using(var a=Read(r,true))using(var b=Read(r,false)){if(Same(Corners,Edges(a))&&Same(Corners,Edges(b)))AfterEqual++;}}
 public static int Paint(Rect r) {
  if(!SameRect(r,Recorded))throw new InvalidOperationException("Visible geometry changed.");
  using(var b=Read(r,true)){
   int w=b.Width,h=b.Height,n=0,exact=0;bool corners=Same(Corners,Edges(b));
   for(int y=0;y<h;y++)for(int x=0;x<w;x++){var c=b.GetPixel(x,y);if(c.R==133&&c.G==173&&c.B==205)exact++;if((Math.Abs(c.R-133)<=8&&Math.Abs(c.G-173)<=8&&Math.Abs(c.B-205)<=8)||(Math.Abs(c.R-181)<=8&&Math.Abs(c.G-213)<=8&&Math.Abs(c.B-234)<=8))n++;}
   ExactBand=Math.Max(ExactBand,exact);if(corners&&exact>=200)TransparentCorners++;if(!corners&&exact>=200)OpaqueSamples++;return n;
  }
 }
}
'@ -ReferencedAssemblies System.Drawing
Stage 'compiled'
$baseline=New-Object GhostFixture+Point
if (![GhostFixture]::GetCursorPos([ref]$baseline)) { Stage 'pointer-unavailable'; throw 'Cannot get native pointer' }
Stage 'baseline'
$ready=Join-Path $Root 'ghost-ready';$stop=Join-Path $Root 'ghost-stop';$out=Join-Path $Root 'ghost-result.json'
if (@([GhostFixture]::Find($TargetPid)).Count -ne 0) { Stage 'pre-consent-visible'; throw 'Native ghost visible before core consent' }
Stage 'pre-consent-absent'
Stage 'hidden-window'
$hidden=@([GhostFixture]::FindAll($TargetPid,$false))
if($hidden.Count -ne 1){throw 'Expected exact hidden owned cursor'}
Stage 'hidden-geometry'
$surface=@([GhostFixture]::Surfaces($TargetPid))
if($surface.Count -ne 1){Stage 'synthetic-surface-not-unique';throw 'Expected one native owned background'}
$geometryBefore=[GhostFixture]::GeometryKind($hidden[0],$surface[0],$TargetPid)
$priorDpi=[GhostFixture]::SetThreadDpiAwarenessContext([IntPtr](-4))
if($priorDpi -eq [IntPtr]::Zero){Stage 'dpi-context-unavailable';throw 'Native physical DPI context unavailable'}
$geometryAfter=[GhostFixture]::GeometryKind($hidden[0],$surface[0],$TargetPid)
Stage ('geometry-'+$geometryAfter)
if($geometryAfter -ne 'exact-owned'){throw 'Exact hidden cursor and owned synthetic surface geometry not attested'}
if(![GhostFixture]::GetCursorPos([ref]$baseline)){throw 'Physical native pointer unavailable'}
$rect=New-Object GhostFixture+Rect
if(![GhostFixture]::GetWindowRect($hidden[0],[ref]$rect)){throw 'Hidden cursor geometry unavailable'}
$probePoint=New-Object GhostFixture+Point;$probePoint.X=$rect.L+12;$probePoint.Y=$rect.T+12
Stage 'hidden-surface'
if(![GhostFixture]::OwnedSurface($probePoint,$TargetPid)){Stage ('hidden-surface-'+[GhostFixture]::SurfaceKind($probePoint,$TargetPid));throw 'Hidden cursor not over owned synthetic background'}
Stage 'hidden-pixel-baseline'
try{[GhostFixture]::Baseline($rect);[GhostFixture]::SetFocusBaseline($surface[0])}catch{Stage ('hidden-baseline-'+[GhostFixture]::BaselineReason);throw}
Stage 'hidden-baseline-attested'
[IO.File]::WriteAllText($ready,'ready')
Stage 'ready'
$visible=0;$foregroundGhost=0;$foregroundStable=0;$foregroundOther=0;$noActivate=0;$painted=0;$paintErrors=0;$oldRejected=0;$clickThrough=0;$pointerStable=$true;$notFocused=$true;$multiple=$false;$preConsent=$false
$arm=Join-Path $Root 'ghost-armed';$deadline=[DateTime]::UtcNow.AddSeconds(150)
while (![IO.File]::Exists($stop) -and [DateTime]::UtcNow -lt $deadline) {
 $windows=@([GhostFixture]::Find($TargetPid))
 if ($windows.Count -gt 1) {$multiple=$true}
 if ($windows.Count -eq 1) {
  if (![IO.File]::Exists($arm)) {$preConsent=$true}
  $h=$windows[0];$r=New-Object GhostFixture+Rect;$p=New-Object GhostFixture+Point
  if ([GhostFixture]::GetWindowRect($h,[ref]$r) -and [GhostFixture]::GetCursorPos([ref]$p)) {
   $visible++
   if(![GhostFixture]::OwnedSurface($probePoint,$TargetPid)){throw 'Visible cursor not over owned synthetic background'}
   if ($p.X -ne $baseline.X -or $p.Y -ne $baseline.Y) {$pointerStable=$false}
   $f=[GhostFixture]::FocusKind($h,$surface[0])
   if($f -eq 'ghost'){$foregroundGhost++;$notFocused=$false}elseif($f -eq 'stable'){$foregroundStable++}else{$foregroundOther++;$notFocused=$false}
   if(([GhostFixture]::GetWindowLong($h,-20) -band 0x08000000) -ne 0){$noActivate++}
   try {if ([GhostFixture]::OldRejected($r)){$oldRejected++};if ([GhostFixture]::Paint($r) -ge 20) {$painted++}} catch {$paintErrors++}
   $point=New-Object GhostFixture+Point;$point.X=$r.L+12;$point.Y=$r.T+12
   $under=[GhostFixture]::GetAncestor([GhostFixture]::WindowFromPoint($point),2)
   if ($under -ne [IntPtr]::Zero -and $under -ne $h -and (([GhostFixture]::GetWindowLong($h,-20) -band 0x20) -ne 0)) {$clickThrough++}
  }
 }
 Start-Sleep -Milliseconds 25
}
if(@([GhostFixture]::Find($TargetPid)).Count -ne 0){throw 'Cursor remains visible after hide'}
$after=New-Object GhostFixture+Rect
if(![GhostFixture]::GetWindowRect($hidden[0],[ref]$after)){throw 'After-hide cursor geometry unavailable'}
[GhostFixture]::After($after)
$afterFocus=[GhostFixture]::FocusKind($hidden[0],$surface[0])
Stage 'finished'
[IO.File]::WriteAllText($out,([pscustomobject]@{visible=$visible;foregroundGhost=$foregroundGhost;foregroundStable=$foregroundStable;foregroundOther=$foregroundOther;noActivate=$noActivate;afterFocus=$afterFocus;painted=$painted;paintErrors=$paintErrors;oldRejected=$oldRejected;exactBand=[GhostFixture]::ExactBand;transparentCorners=[GhostFixture]::TransparentCorners;opaqueSamples=[GhostFixture]::OpaqueSamples;geometryBefore=$geometryBefore;geometryAfter=$geometryAfter;hiddenBaseline=[GhostFixture]::HiddenBaseline;afterEqual=[GhostFixture]::AfterEqual;clickThrough=$clickThrough;pointerStable=$pointerStable;notFocused=$notFocused;multiple=$multiple;preConsent=$preConsent} | ConvertTo-Json -Compress))
