using System;
using System.Drawing;
using System.Windows.Forms;

internal static class Program
{
    [STAThread]
    static void Main()
    {
        Application.EnableVisualStyles();
        using var form = new Form { Text = "FreefallCoreFixtureEditor", ClientSize = new Size(760,440), StartPosition = FormStartPosition.CenterScreen, BackColor = Color.FromArgb(220,0,180) };
        var field = new TextBox { Multiline = true, Location = new Point(45,105), Size = new Size(670,270), BackColor = Color.FromArgb(180,245,210) };
        form.Controls.Add(field);
        form.Shown += (_,_) => { form.Activate(); field.Focus(); };
        Application.Run(form);
    }
}
