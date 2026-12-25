using System.Diagnostics;
using System.Drawing;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using Microsoft.Web.WebView2.Core;
using Microsoft.Web.WebView2.WinForms;

internal static class Program
{
    static void ConsentUi(string profile,string status)
    {
        Application.SetHighDpiMode(HighDpiMode.SystemAware);
        Application.EnableVisualStyles();
        using var form=new Form{Text="Freefall",ClientSize=new Size(850,600),StartPosition=FormStartPosition.CenterScreen};
        using var ghost=new Form{Text="Freefall virtual cursor",ShowInTaskbar=false,FormBorderStyle=FormBorderStyle.None,ClientSize=new Size(48,48)};
        _=ghost.Handle;
        using var web=new WebView2{Dock=DockStyle.Fill};
        form.Controls.Add(web);
        form.Shown+=async (_,_)=>{
            try{
                var environment=await CoreWebView2Environment.CreateAsync(null,profile);
                await web.EnsureCoreWebView2Async(environment);
                var events=new List<Dictionary<string,JsonElement>>();
                web.CoreWebView2.WebMessageReceived+=(_,e)=>{
                    var value=JsonSerializer.Deserialize<Dictionary<string,JsonElement>>(e.TryGetWebMessageAsString());
                    if(value==null||!value.ContainsKey("kind")||!value.ContainsKey("accepted"))return;
                    events.Add(value);
                    File.WriteAllText(status,JsonSerializer.Serialize(events));
                };
                web.NavigateToString("<html><body><p>Native synthetic sequential consent fixture</p><dialog id=\"dialog\"><form method=\"dialog\"><h2 id=\"dialog-title\"></h2><p id=\"dialog-body\"></p><footer><button value=\"cancel\">Cancel</button><button id=\"dialog-confirm\" value=\"confirm\">Allow this recipient</button></footer></form></dialog><script>const $=s=>document.querySelector(s),L={t:s=>s};function question(title,body,confirm=L.t(\"Continue\")){const d=$('#dialog');if(d.open)d.close('cancel');$('#dialog-title').textContent=title;$('#dialog-body').textContent=body;$('#dialog-confirm').textContent=confirm;return new Promise(resolve=>{d.addEventListener('close',()=>resolve(d.returnValue==='confirm'),{once:true});d.showModal()})};(async()=>{const remote=await question(\"OpenCode service remote consent\",\"Synthetic exact remote disclosure\",\"Allow this recipient\");chrome.webview.postMessage(JSON.stringify({kind:\"remote\",accepted:remote}));if(remote){const core=await question(\"Screen sharing consent\",\"Synthetic exact original disclosure\",\"Allow this recipient\");chrome.webview.postMessage(JSON.stringify({kind:\"core\",accepted:core}));}})();</script></body></html>");
            }catch{File.WriteAllText(status,"[]");}
        };
        Application.Run(form);
    }

    static void GhostUi(string profile,string status)
    {
        Application.SetHighDpiMode(HighDpiMode.SystemAware);
        Application.EnableVisualStyles();
        using var form=new Form{Text="Freefall",ClientSize=new Size(850,600),StartPosition=FormStartPosition.CenterScreen};
        using var ghost=new Form{Text="Freefall virtual cursor",ShowInTaskbar=false,FormBorderStyle=FormBorderStyle.None,ClientSize=new Size(48,48)};
        _=ghost.Handle;
        using var web=new WebView2{Dock=DockStyle.Fill};
        form.Controls.Add(web);
        form.Shown+=async (_,_)=>{
            try{
                var environment=await CoreWebView2Environment.CreateAsync(null,profile);
                await web.EnsureCoreWebView2Async(environment);
                var done=new TaskCompletionSource<bool>();
                web.NavigationCompleted+=(_,e)=>done.TrySetResult(e.IsSuccess);
                web.NavigateToString("<html><body><dialog id='proof'><h2>Screen sharing consent</h2><p>Synthetic local modal for observer readiness only.</p><button>Cancel</button></dialog><script>document.getElementById('proof').showModal()</script></body></html>");
                if(!await done.Task.WaitAsync(TimeSpan.FromSeconds(20)))throw new InvalidOperationException();
                var open=await web.CoreWebView2.ExecuteScriptAsync("document.getElementById('proof').open");
                File.WriteAllText(status,JsonSerializer.Serialize(new{modal=open=="true",main=form.Visible,hidden=!ghost.Visible}));
            }catch{File.WriteAllText(status,JsonSerializer.Serialize(new{modal=false,main=false,hidden=false}));}
        };
        Application.Run(form);
    }

    [STAThread]
    static void Main(string[] args)
    {
        if(Environment.GetEnvironmentVariable("FREEFALL_HOST_PROBE")!="1") return;
        try
        {
            if(args.Length==3&&args[0]=="consent-ui"){ConsentUi(args[1],args[2]);return;}
            if(args.Length==3&&args[0]=="ghost-ui"){GhostUi(args[1],args[2]);return;}
            if(args.Length==4&&args[0]=="extract"){MsiStatic.Extract(args[1],args[2],args[3]);return;}
            if(args.Length==2&&args[0]=="fixture"){MsiStatic.Fixture(args[1]);return;}
            if(args.Length!=3||args[0]!="gui")throw new ArgumentException("Expected GUI profile and status paths.");
            string profile=Path.GetFullPath(args[1]), status=Path.GetFullPath(args[2]);
            Application.SetHighDpiMode(HighDpiMode.SystemAware);
            Application.EnableVisualStyles();
            var form=new Form{Text="FreefallSyntheticWebViewProbe",WindowState=FormWindowState.Normal,ClientSize=new Size(650,350),StartPosition=FormStartPosition.CenterScreen,TopMost=true};
            var panel=new Panel{Dock=DockStyle.Top,Height=50,BackColor=Color.FromArgb(220,0,180)};
            var web=new WebView2{Dock=DockStyle.Fill};
            form.Controls.Add(web);form.Controls.Add(panel);
            form.Shown+=async (_,_)=>{
                string? version=null, marker=null, error=null;bool pixel=false;
                try{
                    form.Activate();await Task.Delay(350);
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
                    bool clicked=false;string typed="";
                    web.CoreWebView2.WebMessageReceived+=(_,eventArgs)=>{try{var value=JsonSerializer.Deserialize<Dictionary<string,string>>(eventArgs.TryGetWebMessageAsString());if(value==null)return;if(value.TryGetValue("kind",out var kind)&&kind=="click")clicked=true;else if(kind=="input"&&value.TryGetValue("value",out var v)&&v.Length<=128)typed=v;File.WriteAllText(status+".action",JsonSerializer.Serialize(new{clicked,typed}));}catch{}};
                    var completion=new TaskCompletionSource<bool>();
                    web.NavigationCompleted+=(_,e)=>completion.TrySetResult(e.IsSuccess);
                    web.NavigateToString("<html><title>Freefall synthetic local marker</title><body><p id='proof'>FREEFALL HOST PROBE</p><button aria-label='Synthetic host action' onclick=\"chrome.webview.postMessage(JSON.stringify({kind:\'click\'}))\">Synthetic host action</button><input aria-label='Synthetic text input' oninput=\"chrome.webview.postMessage(JSON.stringify({kind:\'input\',value:this.value}))\"></body></html>");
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
