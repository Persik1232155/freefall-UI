using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Runtime.InteropServices;
using System.Windows.Forms;

internal static class Program
{
    [StructLayout(LayoutKind.Sequential)] struct Rect { public int Left,Top,Right,Bottom; }
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h,out Rect r);
    [STAThread]
    static void Main(string[] args)
    {
        if(args.Length!=3||Environment.GetEnvironmentVariable("GITHUB_ACTIONS")!="true"||Environment.GetEnvironmentVariable("FREEFALL_CI_LOOPBACK_GUARD")!="1")return;
        using var editor=Process.GetProcessById(int.Parse(args[0]));
        if(!string.Equals(editor.MainModule?.FileName,Path.GetFullPath(args[1]),StringComparison.OrdinalIgnoreCase)||editor.MainWindowTitle!="FreefallFixtureEditor"||!GetWindowRect(editor.MainWindowHandle,out var b))throw new InvalidOperationException();
        Application.EnableVisualStyles();
        using var form=new Form{Text="Freefall synthetic cover",FormBorderStyle=FormBorderStyle.None,StartPosition=FormStartPosition.Manual,Bounds=Rectangle.FromLTRB(b.Left,b.Top,b.Right,b.Bottom),TopMost=true,ShowInTaskbar=false,BackColor=Color.FromArgb(30,40,50)};
        form.Shown+=(_,_)=>{form.Activate();File.WriteAllText(args[2],"ready");};
        Application.Run(form);
    }
}
