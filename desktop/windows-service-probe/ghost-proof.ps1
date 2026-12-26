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
 [StructLayout(LayoutKind.Sequential)] public struct GuiInfo {public uint cbSize,flags;public IntPtr active,focus,capture,menuOwner,moveSize,caret;public Rect caretRect;}
 [DllImport("user32.dll")] public static extern bool GetGUIThreadInfo(uint threadId,ref GuiInfo info);
 [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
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
 public static IntPtr[] Find(int pid) {
  var found=new List<IntPtr>(); EnumWindows((h,p)=>{uint id;GetWindowThreadProcessId(h,out id);if(id==pid&&IsWindowVisible(h)){var t=new StringBuilder(128);GetWindowText(h,t,t.Capacity);if(t.ToString()=="Freefall virtual cursor")found.Add(h);}return true;},IntPtr.Zero);return found.ToArray();
 }
 public static bool FocusAway(IntPtr ghost){var g=new GuiInfo{cbSize=(uint)Marshal.SizeOf(typeof(GuiInfo))};if(!GetGUIThreadInfo(0,ref g))throw new System.ComponentModel.Win32Exception();var foreground=GetAncestor(GetForegroundWindow(),2);return foreground!=IntPtr.Zero&&foreground!=ghost&&GetAncestor(g.active,2)!=ghost&&(g.focus==IntPtr.Zero||GetAncestor(g.focus,2)!=ghost);}
 public static int ExactBand=0,PairedCorners=0,PairedChanged=0,HiddenFrames=0;
 static Rect LastRect; static int[] LastPixels=null;static int PairAttempts=0;
 static bool Band(Color c){return (Math.Abs(c.R-133)<=8&&Math.Abs(c.G-173)<=8&&Math.Abs(c.B-205)<=8)||(Math.Abs(c.R-181)<=8&&Math.Abs(c.G-213)<=8&&Math.Abs(c.B-234)<=8);}
 static Bitmap Read(Rect r,bool composite){
  int w=r.R-r.L,h=r.B-r.T;if(w<24||h<24||w>128||h>128)throw new ArgumentException();
  var b=new Bitmap(w,h);
  try{using(var g=Graphics.FromImage(b)){if(!composite)g.CopyFromScreen(r.L,r.T,0,0,b.Size,CopyPixelOperation.SourceCopy);
  else{var src=GetDC(IntPtr.Zero);if(src==IntPtr.Zero)throw new System.ComponentModel.Win32Exception();try{var dst=g.GetHdc();try{if(!BitBlt(dst,0,0,w,h,src,r.L,r.T,0x40CC0020u))throw new System.ComponentModel.Win32Exception();}finally{g.ReleaseHdc(dst);}}finally{ReleaseDC(IntPtr.Zero,src);}}}return b;}catch{b.Dispose();throw;}
 }
 public static int Paint(Rect r){
  using(var b=Read(r,true)){
   int w=b.Width,h=b.Height,n=0,exact=0;var pixels=new int[w*h];
   for(int y=0;y<h;y++)for(int x=0;x<w;x++){var c=b.GetPixel(x,y);pixels[y*w+x]=c.ToArgb();if(Band(c))n++;if(c.R==133&&c.G==173&&c.B==205)exact++;}
   ExactBand=Math.Max(ExactBand,exact);
   if(n>=20&&exact>=200){LastRect=r;LastPixels=pixels;PairAttempts=0;}
   return n;
  }
 }
 public static bool Pending(){return LastPixels!=null;}
 public static void PairHidden(){
  if(LastPixels==null)return;
  var pixels=LastPixels;PairAttempts++;
  using(var a=Read(LastRect,true))using(var b=Read(LastRect,false)){
   int w=a.Width,h=a.Height,changed=0;bool corners=true;
   foreach(var p in new[]{new Point{X=1,Y=1},new Point{X=w-2,Y=1},new Point{X=1,Y=h-2},new Point{X=w-2,Y=h-2}}){int n=a.GetPixel(p.X,p.Y).ToArgb();corners=corners&&n==b.GetPixel(p.X,p.Y).ToArgb()&&pixels[p.Y*w+p.X]==n;}
   for(int y=0;y<h;y++)for(int x=0;x<w;x++){int old=pixels[y*w+x],after=a.GetPixel(x,y).ToArgb();if(Band(Color.FromArgb(old))&&old!=after&&after==b.GetPixel(x,y).ToArgb())changed++;}
   HiddenFrames++;PairedChanged=Math.Max(PairedChanged,changed);if(corners&&changed>=20){PairedCorners++;LastPixels=null;}else if(PairAttempts>=8)LastPixels=null;
  }
 }
}
'@ -ReferencedAssemblies System.Drawing
Stage 'compiled'
if([GhostFixture]::SetThreadDpiAwarenessContext([IntPtr](-4)) -eq [IntPtr]::Zero){Stage 'dpi-unavailable';throw 'Physical desktop DPI context unavailable'}
$baseline=New-Object GhostFixture+Point
if (![GhostFixture]::GetCursorPos([ref]$baseline)) { Stage 'pointer-unavailable'; throw 'Cannot get native pointer' }
Stage 'baseline'
$ready=Join-Path $Root 'ghost-ready';$stop=Join-Path $Root 'ghost-stop';$out=Join-Path $Root 'ghost-result.json'
if (@([GhostFixture]::Find($TargetPid)).Count -ne 0) { Stage 'pre-consent-visible'; throw 'Native ghost visible before core consent' }
Stage 'pre-consent-absent'
[IO.File]::WriteAllText($ready,'ready')
Stage 'ready'
$visible=0;$painted=0;$paintErrors=0;$focusErrors=0;$noActivate=0;$clickThrough=0;$pointerStable=$true;$notFocused=$true;$multiple=$false;$preConsent=$false
$arm=Join-Path $Root 'ghost-armed';$deadline=[DateTime]::UtcNow.AddSeconds(150)
while (![IO.File]::Exists($stop) -and [DateTime]::UtcNow -lt $deadline) {
 $windows=@([GhostFixture]::Find($TargetPid))
 if ($windows.Count -gt 1) {$multiple=$true}
 if ($windows.Count -eq 1) {
  if (![IO.File]::Exists($arm)) {$preConsent=$true;Start-Sleep -Milliseconds 25;continue}
  $h=$windows[0];$r=New-Object GhostFixture+Rect;$p=New-Object GhostFixture+Point
  if ([GhostFixture]::GetWindowRect($h,[ref]$r) -and [GhostFixture]::GetCursorPos([ref]$p)) {
   $visible++
   if ($p.X -ne $baseline.X -or $p.Y -ne $baseline.Y) {$pointerStable=$false}
   try {if(![GhostFixture]::FocusAway($h)){$notFocused=$false}} catch {$focusErrors++}
   if(([GhostFixture]::GetWindowLong($h,-20) -band 0x08000000) -ne 0){$noActivate++}
   try {if ([GhostFixture]::Paint($r) -ge 20) {$painted++}} catch {$paintErrors++}
   $point=New-Object GhostFixture+Point;$point.X=$r.L+12;$point.Y=$r.T+12
   $under=[GhostFixture]::GetAncestor([GhostFixture]::WindowFromPoint($point),2)
   if ($under -ne [IntPtr]::Zero -and $under -ne $h -and (([GhostFixture]::GetWindowLong($h,-20) -band 0x20) -ne 0)) {$clickThrough++}
  }
 }elseif($windows.Count -eq 0 -and [IO.File]::Exists($arm) -and [GhostFixture]::Pending()){
  try{[GhostFixture]::PairHidden()}catch{$paintErrors++}
 }
 Start-Sleep -Milliseconds 25
}
$hiddenAfter=@([GhostFixture]::Find($TargetPid)).Count -eq 0
if($hiddenAfter -and [IO.File]::Exists($arm)){for($i=0;$i -lt 8 -and [GhostFixture]::Pending();$i++){if(@([GhostFixture]::Find($TargetPid)).Count -ne 0){$hiddenAfter=$false;break};try{[GhostFixture]::PairHidden()}catch{$paintErrors++;break};Start-Sleep -Milliseconds 50}}
Stage 'finished'
[IO.File]::WriteAllText($out,([pscustomobject]@{visible=$visible;painted=$painted;paintErrors=$paintErrors;focusErrors=$focusErrors;noActivate=$noActivate;exactBand=[GhostFixture]::ExactBand;pairedCorners=[GhostFixture]::PairedCorners;pairedChanged=[GhostFixture]::PairedChanged;hiddenFrames=[GhostFixture]::HiddenFrames;hiddenAfter=$hiddenAfter;clickThrough=$clickThrough;pointerStable=$pointerStable;notFocused=$notFocused;multiple=$multiple;preConsent=$preConsent} | ConvertTo-Json -Compress))
