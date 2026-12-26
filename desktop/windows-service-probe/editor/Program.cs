using System;
using System.Drawing;
using System.IO;
using System.Windows.Forms;

internal static class Program
{
    [STAThread]
    static void Main(string[] args)
    {
        if(args.Length!=1||Environment.GetEnvironmentVariable("GITHUB_ACTIONS")!="true"||Environment.GetEnvironmentVariable("FREEFALL_CI_LOOPBACK_GUARD")!="1")return;
        var root=Path.GetFullPath(Environment.GetEnvironmentVariable("FREEFALL_FIXTURE_ROOT")??throw new InvalidOperationException());
        var output=Path.GetFullPath(args[0]);
        if(!string.Equals(Path.GetDirectoryName(output),root,StringComparison.OrdinalIgnoreCase)||Path.GetFileName(output)!="editor-value.txt")throw new InvalidOperationException();
        Application.EnableVisualStyles();
        using var form = new Form { Text = "FreefallFixtureEditor", ClientSize = new Size(760,440), StartPosition = FormStartPosition.CenterScreen, FormBorderStyle=FormBorderStyle.FixedSingle, MaximizeBox=false, BackColor = Color.FromArgb(220,0,180) };
        var label=new Label { Text="Synthetic test editor. Type the requested phrase into the field below.", Font=new Font("Segoe UI",14), ForeColor=Color.White, Location=new Point(32,25), Size=new Size(685,55) };
        var field = new TextBox { AccessibleName="Freefall synthetic editor field", Multiline = true, Font=new Font("Segoe UI",22), Location = new Point(45,105), Size = new Size(670,270), BackColor = Color.FromArgb(180,245,210), ForeColor=Color.Black };
        field.TextChanged+=(_,_)=>File.WriteAllText(output,field.Text);
        form.Controls.Add(label);
        form.Controls.Add(field);
        form.Shown += (_,_) => { form.Activate(); field.Focus(); File.WriteAllText(output,""); };
        Application.Run(form);
    }
}
