using System.Diagnostics;
using System.Drawing;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using Microsoft.Web.WebView2.Core;
using Microsoft.Web.WebView2.WinForms;

internal static class Program
{
    [STAThread]
    static void Main(string[] args)
    {
        if(Environment.GetEnvironmentVariable("FREEFALL_HOST_PROBE")!="1") return;
        try
        {
            if(args.Length==4&&args[0]=="extract"){MsiStatic.Extract(args[1],args[2],args[3]);return;}
            if(args.Length==2&&args[0]=="fixture"){MsiStatic.Fixture(args[1]);return;}
            if(args.Length!=3||args[0]!="gui")throw new ArgumentException("Expected GUI profile and status paths.");
            string profile=Path.GetFullPath(args[1]), status=Path.GetFullPath(args[2]);
            Application.SetHighDpiMode(HighDpiMode.SystemAware);
            Application.EnableVisualStyles();
            var form=new Form{Text=Path.GetFileName(profile).StartsWith("isolated",StringComparison.Ordinal)?"Freefall Desktop":"Freefall",WindowState=FormWindowState.Normal,ClientSize=new Size(900,620),StartPosition=FormStartPosition.CenterScreen,TopMost=true};
            using var hidden=new Form{Text=form.Text,ClientSize=new Size(900,620)};_ = hidden.Handle;
            using var decoy=new Form{Text="Freefall virtual cursor",ShowInTaskbar=false,FormBorderStyle=FormBorderStyle.None,ClientSize=new Size(48,48),StartPosition=FormStartPosition.Manual,Location=new Point(8,8)};
            var panel=new Panel{Dock=DockStyle.Top,Height=50,BackColor=Color.FromArgb(220,0,180)};
            var web=new WebView2{Dock=DockStyle.Fill};
            form.Controls.Add(web);form.Controls.Add(panel);
            form.Shown+=async (_,_)=>{
                string? version=null, marker=null, error=null;bool pixel=false;
                try{
                    decoy.Show();form.Activate();await Task.Delay(350);
                    using(var bitmap=new Bitmap(4,4)){
                        using var graphics=Graphics.FromImage(bitmap);
                        var origin=panel.PointToScreen(new Point(18,18));
                        graphics.CopyFromScreen(origin,Point.Empty,new Size(4,4));
                        var color=bitmap.GetPixel(2,2);
                        pixel=color.R>160&&color.G<70&&color.B>110;
                    }
                    version=CoreWebView2Environment.GetAvailableBrowserVersionString();
                    var environment=await CoreWebView2Environment.CreateAsync(null,profile);
                    await web.EnsureCoreWebView2Async(environment);
                    bool clicked=false,wrong=false,opened=false,row=false,confirmed=false,uncheckedSync=false;string typed="",choice="";
                    web.CoreWebView2.WebMessageReceived+=(_,eventArgs)=>{try{var value=JsonSerializer.Deserialize<Dictionary<string,string>>(eventArgs.TryGetWebMessageAsString());if(value==null)return;if(value.TryGetValue("kind",out var kind)&&kind=="click"){clicked=true;opened=true;}else if(kind=="row")row=true;else if(kind=="confirm"&&value.TryGetValue("value",out var returned)&&returned=="confirm")confirmed=true;else if(kind=="sync"&&value.TryGetValue("value",out var sync)&&sync=="false")uncheckedSync=true;else if(kind=="wrong")wrong=true;else if(kind=="input"&&value.TryGetValue("value",out var v)&&v.Length<=128)typed=v;else if(kind=="choice"&&value.TryGetValue("value",out var c)&&c.Length<=32)choice=c;File.WriteAllText(status+".action",JsonSerializer.Serialize(new{clicked,wrong,opened,row,confirmed,uncheckedSync,typed,choice}));}catch{}};
                    var completion=new TaskCompletionSource<bool>();
                    web.NavigationCompleted+=(_,e)=>completion.TrySetResult(e.IsSuccess);
                    web.NavigateToString("<html><title>Freefall synthetic local marker</title><body><p id='proof'>FREEFALL HOST PROBE</p><p>Could not create the GUI&#39;s private Freefall session.</p><p>Freefall could not establish the local brain&#8217;s identity. No new session should be trusted; stop and retry.</p><p>UNTRUSTED SYNTHETIC UNKNOWN TEXT</p><p>brain verified: it is the brain this launch started<br>consent: accepted for synthetic fixture<br>c_000000000001 ok=true<br>c_000000000001 ok=true<br>c_000000000002 ok=true<br>c_000000000003 ok=false</p><button id='model-picker-toggle' aria-expanded='false' aria-controls='model-picker' title='Select model' onclick=\"this.setAttribute('aria-expanded','true');document.getElementById('model-picker').hidden=false;chrome.webview.postMessage(JSON.stringify({kind:'click'}))\"><span>Select model</span></button><div role='status'><button aria-label='Select model' onclick=\"chrome.webview.postMessage(JSON.stringify({kind:'wrong'}))\">Select model</button></div><section id='model-picker' aria-label='Select model' hidden><button id='fixture-model-row' aria-pressed='false' onclick=\"this.setAttribute('aria-pressed','true');chrome.webview.postMessage(JSON.stringify({kind:'row'}));document.getElementById('dialog').showModal()\"><span><strong>Synthetic Fable</strong><small>fixture-gateway/model-alias</small></span></button></section><dialog id='dialog'><form method='dialog' id='dialog-form'><h2 id='dialog-title'>Connect OpenCode?</h2><div id='dialog-body'>Freefall connects to OpenCode on this computer. If your installation is older, Freefall uses a separate compatible runtime and makes a private temporary copy of only the connection settings and chosen saved key for the model you select. Freefall does not upgrade or rewrite your original configuration or sign-in. No chat history is copied. OpenCode may update its own cache or logs when it starts, use configured plugins and make network requests. The temporary copy is deleted when synchronization is disabled or the app closes. No task starts until separate approval. fixture-gateway/model-alias</div><footer><button value='cancel'>Cancel</button><button value='confirm' id='dialog-confirm'>Connect OpenCode</button></footer></form></dialog><input id='prompt' aria-label='Synthetic text input' oninput=\"chrome.webview.postMessage(JSON.stringify({kind:'input',value:this.value}))\"><label for='timeout'>Task timeout</label><select id='timeout' onchange=\"chrome.webview.postMessage(JSON.stringify({kind:'choice',value:this.value}))\"><option value='30'>30 seconds</option><option value='60'>60 seconds</option><option value='120' selected>120 seconds</option><option value='300'>300 seconds</option><option value='0'>No time limit (∞)</option></select><label><input id='opencode-sync' type='checkbox' checked onchange=\"chrome.webview.postMessage(JSON.stringify({kind:'sync',value:String(this.checked)}))\">Enable synchronization</label><script>const dialog=document.getElementById('dialog');dialog.addEventListener('close',()=>chrome.webview.postMessage(JSON.stringify({kind:'confirm',value:dialog.returnValue})));</script></body></html>");
                    if(!await completion.Task.WaitAsync(TimeSpan.FromSeconds(20)))throw new InvalidOperationException("Local navigation failed.");
                    marker=await web.CoreWebView2.ExecuteScriptAsync("document.querySelector('#proof').textContent");
                }catch(Exception e){error=e.GetType().Name+" HRESULT "+e.HResult.ToString("X8");}
                File.WriteAllText(status,JsonSerializer.Serialize(new{interactive=Environment.UserInteractive,session=Process.GetCurrentProcess().SessionId,windowVisible=form.Visible,windowHandle=form.Handle.ToInt64(),screenCount=Screen.AllScreens.Length,pixel,version,marker,error}));
            };
            Application.Run(form);
        }
        catch(Exception e){if(args.Length==2&&args[0]=="fixture"){try{File.WriteAllText(Path.Combine(args[1],"fixture-error.txt"),e.GetType().Name+": "+e.Message);}catch{}}if(args.Length==4&&args[0]=="extract"){try{File.WriteAllText(Path.Combine(args[2],"extract-error.txt"),e.GetType().Name+": "+e.Message);}catch{}}Console.Error.WriteLine(e.GetType().Name+": "+e.Message);Environment.ExitCode=1;}
    }
}

internal static class MsiStatic
{
    [DllImport("msi.dll",CharSet=CharSet.Unicode,EntryPoint="MsiOpenDatabaseW")]static extern uint OpenDatabase(string path,IntPtr mode,out uint db);
    [DllImport("msi.dll",CharSet=CharSet.Unicode,EntryPoint="MsiDatabaseOpenViewW")]static extern uint OpenView(uint db,string query,out uint view);
    [DllImport("msi.dll",EntryPoint="MsiViewExecute")]static extern uint Execute(uint view,uint record);
    [DllImport("msi.dll",EntryPoint="MsiViewFetch")]static extern uint Fetch(uint view,out uint record);
    [DllImport("msi.dll",EntryPoint="MsiCloseHandle")]static extern uint Close(uint handle);
    [DllImport("msi.dll",CharSet=CharSet.Unicode,EntryPoint="MsiRecordGetStringW")]static extern uint GetString(uint rec,uint field,StringBuilder? buffer,ref uint size);
    [DllImport("msi.dll",EntryPoint="MsiRecordReadStream")]static extern uint ReadStream(uint rec,uint field,[Out]byte[] buffer,ref uint size);
    [DllImport("msi.dll",EntryPoint="MsiCreateRecord")]static extern uint CreateRecord(uint fields);
    [DllImport("msi.dll",CharSet=CharSet.Unicode,EntryPoint="MsiRecordSetStringW")]static extern uint SetString(uint rec,uint field,string value);
    [DllImport("msi.dll",CharSet=CharSet.Unicode,EntryPoint="MsiRecordSetStreamW")]static extern uint SetStream(uint rec,uint field,string path);
    [DllImport("msi.dll",EntryPoint="MsiDatabaseCommit")]static extern uint Commit(uint db);
    static void Check(uint code,string step){if(code!=0)throw new InvalidOperationException(step+" failed with Windows Installer status "+code);}
    static string Text(uint rec,uint field){uint size=0;uint rc=GetString(rec,field,null,ref size);if(rc!=0&&rc!=234)Check(rc,"Read MSI field size");var buffer=new StringBuilder((int)size+1);size=(uint)buffer.Capacity;Check(GetString(rec,field,buffer,ref size),"Read MSI field");return buffer.ToString();}
    static List<string[]> Rows(uint db,string sql,int fields)
    {
        Check(OpenView(db,sql,out uint view),"Open MSI view");try{Check(Execute(view,0),"Execute MSI view");var rows=new List<string[]>();while(true){uint rc=Fetch(view,out uint rec);if(rc==259)break;Check(rc,"Fetch MSI row");try{var row=new string[fields];for(int i=0;i<fields;i++)row[i]=Text(rec,(uint)i+1);rows.Add(row);}finally{Close(rec);}}return rows;}finally{Close(view);}
    }
    static void Sql(uint db,string sql,uint record=0){Check(OpenView(db,sql,out uint view),"Open MSI statement");try{Check(Execute(view,record),"Execute MSI statement");}finally{Close(view);}}
    static void Stream(uint db,string name,string path)
    {
        Check(OpenView(db,"SELECT `Name`, `Data` FROM `_Streams`",out uint view),"Open MSI streams");
        try{Check(Execute(view,0),"Execute MSI streams");while(true){uint rc=Fetch(view,out uint rec);if(rc==259)throw new InvalidOperationException("Embedded MSI cabinet is missing.");Check(rc,"Fetch MSI stream");try{if(Text(rec,1)!=name)continue;using var output=File.Open(path,FileMode.CreateNew,FileAccess.Write);var buffer=new byte[65536];while(true){uint count=(uint)buffer.Length;Check(ReadStream(rec,2,buffer,ref count),"Read embedded MSI cabinet");if(count==0)break;output.Write(buffer,0,(int)count);}return;}finally{Close(rec);}}}finally{Close(view);}
    }
    static void RunSystem(string name,params string[] args){var exe=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Windows),"System32",name);var info=new ProcessStartInfo(exe){UseShellExecute=false,CreateNoWindow=true};if(name=="makecab.exe"&&args.Length>=2)info.WorkingDirectory=Path.GetDirectoryName(args[1])!;foreach(string arg in args)info.ArgumentList.Add(arg);using var p=Process.Start(info)??throw new InvalidOperationException("System extraction process did not start.");if(!p.WaitForExit(180000)){p.Kill(true);throw new TimeoutException("System extraction timed out.");}if(p.ExitCode!=0)throw new InvalidOperationException(name+" failed with status "+p.ExitCode);}
    static string Name(string value){var n=value.Split('|').Last();if(string.IsNullOrEmpty(n)||n=="."||n==".."||n.IndexOfAny(Path.GetInvalidFileNameChars())>=0||n.Contains('/')||n.Contains('\\'))throw new InvalidOperationException("Unsafe MSI payload name.");return n;}
    static string? Relative(string id,string root,Dictionary<string,string[]> dirs){var names=new Stack<string>();var seen=new HashSet<string>();while(id!=root){if(!seen.Add(id)||!dirs.TryGetValue(id,out var d))return null;var target=d[2].Split(':')[0];if(target!=".")names.Push(Name(target));id=d[1];if(id.Length==0)return null;}return string.Join(Path.DirectorySeparatorChar,names);}
    public static void Extract(string msi,string output,string appName)
    {
        if(Directory.Exists(output)&&Directory.EnumerateFileSystemEntries(output).Any())throw new InvalidOperationException("MSI extraction output is not empty.");
        Directory.CreateDirectory(output);string scratch=Path.Combine(Path.GetTempPath(),"FreefallMsiStatic-"+Guid.NewGuid().ToString("N"));Directory.CreateDirectory(scratch);
        Check(OpenDatabase(Path.GetFullPath(msi),IntPtr.Zero,out uint db),"Open MSI read-only");
        try{
            var files=Rows(db,"SELECT `File`, `Component_`, `FileName`, `FileSize`, `Sequence` FROM `File`",5);
            var dirs=Rows(db,"SELECT `Directory`, `Directory_Parent`, `DefaultDir` FROM `Directory`",3).ToDictionary(d=>d[0]);
            var comps=Rows(db,"SELECT `Component`, `Directory_` FROM `Component`",2).ToDictionary(d=>d[0],d=>d[1]);
            var rootFile=files.Single(f=>Name(f[2]).Equals(appName,StringComparison.OrdinalIgnoreCase));
            string root=comps[rootFile[1]];
            var media=Rows(db,"SELECT `DiskId`, `LastSequence`, `Cabinet` FROM `Media`",3).OrderBy(d=>int.Parse(d[1])).ToList();
            var cabinets=new Dictionary<string,string>();int count=0;
            foreach(var row in files){
                var rel=Relative(comps[row[1]],root,dirs);if(rel==null)continue;
                int seq=int.Parse(row[4]);var medium=media.First(d=>seq<=int.Parse(d[1]));var cabinet=medium[2];
                if(!cabinet.StartsWith("#",StringComparison.Ordinal))throw new InvalidOperationException("MSI payload is not in verified embedded cabinet.");
                var cabName=Name(cabinet[1..]);
                if(!cabinets.TryGetValue(cabName,out string? extracted)){
                    var cab=Path.Combine(scratch,cabName);Stream(db,cabName,cab);
                    extracted=Path.Combine(scratch,"cab-"+cabinets.Count);Directory.CreateDirectory(extracted);RunSystem("expand.exe","-F:*",cab,extracted);cabinets.Add(cabName,extracted);
                }
                var source=Path.Combine(extracted,Name(row[0]));if(!File.Exists(source)||new FileInfo(source).Length!=long.Parse(row[3]))throw new InvalidOperationException("MSI cabinet size or file identity mismatch.");
                var target=Path.Combine(output,rel,Name(row[2]));Directory.CreateDirectory(Path.GetDirectoryName(target)!);File.Copy(source,target,false);count++;
            }
            if(count==0||!File.Exists(Path.Combine(output,appName)))throw new InvalidOperationException("MSI app payload missing.");
            File.WriteAllText(Path.Combine(scratch,"result.json"),JsonSerializer.Serialize(new{files=count,cabinets=cabinets.Count}));
            Console.WriteLine("Read-only MSI extraction verified "+count+" files from "+cabinets.Count+" embedded cabinets.");
        }finally{Close(db);Directory.Delete(scratch,true);}
    }
    public static void Fixture(string root)
    {
        Directory.CreateDirectory(root);
        File.WriteAllText(Path.Combine(root,"main.txt"),"synthetic executable bytes");
        File.WriteAllText(Path.Combine(root,"one.txt"),"synthetic resource 1");
        File.WriteAllText(Path.Combine(root,"two.txt"),"synthetic resource 2");
        string cab=Path.Combine(root,"fixture.cab");
        string ddf=Path.Combine(root,"fixture.ddf");
        File.WriteAllText(ddf,".OPTION EXPLICIT\r\n.Set CabinetNameTemplate=fixture.cab\r\n.Set DiskDirectoryTemplate=\""+root+"\"\r\n.Set CompressionType=MSZIP\r\n.Set Cabinet=ON\r\n.Set Compress=ON\r\n.Set MaxDiskSize=0\r\n\""+Path.Combine(root,"main.txt")+"\" FileMain\r\n\""+Path.Combine(root,"one.txt")+"\" FileOne\r\n\""+Path.Combine(root,"two.txt")+"\" FileTwo\r\n");
        RunSystem("makecab.exe","/F",ddf);
        string msi=Path.Combine(root,"fixture.msi");Check(OpenDatabase(msi,new IntPtr(3),out uint db),"Create synthetic MSI");
        try{
            Sql(db,"CREATE TABLE `Directory` (`Directory` CHAR(72) NOT NULL, `Directory_Parent` CHAR(72), `DefaultDir` CHAR(255) NOT NULL PRIMARY KEY `Directory`)");
            Sql(db,"CREATE TABLE `Component` (`Component` CHAR(72) NOT NULL, `Directory_` CHAR(72) NOT NULL PRIMARY KEY `Component`)");
            Sql(db,"CREATE TABLE `File` (`File` CHAR(72) NOT NULL, `Component_` CHAR(72) NOT NULL, `FileName` CHAR(255) NOT NULL, `FileSize` LONG NOT NULL, `Sequence` SHORT NOT NULL PRIMARY KEY `File`)");
            Sql(db,"CREATE TABLE `Media` (`DiskId` SHORT NOT NULL, `LastSequence` LONG NOT NULL, `Cabinet` CHAR(255) PRIMARY KEY `DiskId`)");
            Sql(db,"INSERT INTO `Directory` (`Directory`,`DefaultDir`) VALUES ('TARGETDIR','SourceDir')");
            Sql(db,"INSERT INTO `Directory` (`Directory`,`Directory_Parent`,`DefaultDir`) VALUES ('APP','TARGETDIR','SHORT|Synthetic App')");
            Sql(db,"INSERT INTO `Directory` (`Directory`,`Directory_Parent`,`DefaultDir`) VALUES ('RES','APP','resources')");
            Sql(db,"INSERT INTO `Directory` (`Directory`,`Directory_Parent`,`DefaultDir`) VALUES ('NESTED','RES','nested')");
            Sql(db,"INSERT INTO `Component` (`Component`,`Directory_`) VALUES ('Main','APP')");
            Sql(db,"INSERT INTO `Component` (`Component`,`Directory_`) VALUES ('One','RES')");
            Sql(db,"INSERT INTO `Component` (`Component`,`Directory_`) VALUES ('Two','NESTED')");
            Sql(db,"INSERT INTO `File` (`File`,`Component_`,`FileName`,`FileSize`,`Sequence`) VALUES ('FileMain','Main','FIXTURE.EXE|fixture.exe',"+new FileInfo(Path.Combine(root,"main.txt")).Length+",1)");
            Sql(db,"INSERT INTO `File` (`File`,`Component_`,`FileName`,`FileSize`,`Sequence`) VALUES ('FileOne','One','one.txt',"+new FileInfo(Path.Combine(root,"one.txt")).Length+",2)");
            Sql(db,"INSERT INTO `File` (`File`,`Component_`,`FileName`,`FileSize`,`Sequence`) VALUES ('FileTwo','Two','two.txt',"+new FileInfo(Path.Combine(root,"two.txt")).Length+",3)");
            Sql(db,"INSERT INTO `Media` (`DiskId`,`LastSequence`,`Cabinet`) VALUES (1,3,'#fixture.cab')");
            uint row=CreateRecord(2);try{Check(SetString(row,1,"fixture.cab"),"Synthetic stream name");Check(SetStream(row,2,cab),"Synthetic stream data");Sql(db,"INSERT INTO `_Streams` (`Name`,`Data`) VALUES (?,?)",row);}finally{Close(row);}
            Check(Commit(db),"Commit synthetic MSI");
        }finally{Close(db);}
        string output=Path.Combine(root,"extracted");Extract(msi,output,"fixture.exe");
        if(File.ReadAllText(Path.Combine(output,"fixture.exe"))!="synthetic executable bytes"||File.ReadAllText(Path.Combine(output,"resources","one.txt"))!="synthetic resource 1"||File.ReadAllText(Path.Combine(output,"resources","nested","two.txt"))!="synthetic resource 2")throw new InvalidOperationException("Exact synthetic MSI payload mismatch.");
        File.WriteAllText(Path.Combine(root,"fixture-pass.txt"),"PASS native read-only MSI embedded cabinet and nested file mapping");
    }
}
