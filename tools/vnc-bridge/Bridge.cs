// Optional, foreground-only Windows Explorer integration. No service or network socket.
using System;
using System.Collections.Specialized;
using System.IO;
using System.Drawing;
using System.Text;
using System.Runtime.InteropServices;
using System.Windows.Forms;

sealed class Bridge : Form {
    [DllImport("user32.dll")] static extern bool RegisterHotKey(IntPtr w, int id, uint modifiers, uint key);
    [DllImport("user32.dll")] static extern bool UnregisterHotKey(IntPtr w, int id);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern uint GetClipboardSequenceNumber();
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr w, StringBuilder text, int max);
    readonly Label status = new Label { AutoSize=false, Dock=DockStyle.Fill, Padding=new Padding(14) };
    readonly Button toggle = new Button { Dock=DockStyle.Bottom, Height=38 };
    readonly bool tr = System.Globalization.CultureInfo.CurrentUICulture.TwoLetterISOLanguageName=="tr";
    bool active;
    readonly Timer settle = new Timer { Interval = 100 };
    IntPtr pendingWindow;
    string L(string en,string turkish){return tr?turkish:en;}
    Bridge(){
        Text="Notepad. Bridge";
        Font=new Font("Segoe UI",10);
        ClientSize=new Size(460,204);
        FormBorderStyle=FormBorderStyle.FixedDialog;
        MaximizeBox=false;
        StartPosition=FormStartPosition.CenterScreen;
        Controls.Add(status);
        Controls.Add(toggle);
        toggle.Click+=delegate {SetActive(!active);};
        settle.Tick+=delegate {
            settle.Stop();
            if(active && pendingWindow==GetForegroundWindow())TrySend(true);
        };
        Shown+=delegate {SetActive(false);};
        FormClosing+=delegate {SetActive(false);};
    }
    void SetActive(bool on){
        settle.Stop();
        if(active){UnregisterHotKey(Handle,23);UnregisterHotKey(Handle,24);}
        active=false;
        toggle.Text=L("Enable for this session","Bu oturum için etkinleştir");
        status.Text=L("Only use on a trusted VNC session. F23 shares copied Explorer file paths and F24 shares the active folder through the text clipboard. Other connected viewers may see these paths. Close to stop.",
            "Güvendiğiniz VNC oturumunda kullanın. F23, Gezgin'de kopyalanan dosyaların yollarını, F24 ise açık klasörün yolunu metin panosu üzerinden paylaşır. Diğer bağlı izleyiciler de bu yolları görebilir. Durdurmak için kapatın.");
        if(!on)return;
        if(!RegisterHotKey(Handle,23,0,0x86)||!RegisterHotKey(Handle,24,0,0x87)){
            UnregisterHotKey(Handle,23);
            status.Text=L("F23 or F24 is in use.","F23 veya F24 başka bir uygulamada kullanılıyor.");
            return;
        }
        active=true;
        toggle.Text=L("Stop sharing","Paylaşımı durdur");
        status.Text=L("Ready. Minimize this window. Enable Bridge in the VNC viewer and use Ctrl+C / Ctrl+V in File Explorer.","Hazır. Bu pencereyi küçültün. VNC izleyicide Bridge'i açın ve Dosya Gezgini'nde Ctrl+C / Ctrl+V kullanın.");
    }
    static bool Local(string p){
        return p!=null && p.Length>=3 && p[1]==':' && p[2]=='\\' &&
            Char.IsLetter(p[0]) && p[0]<128 && p.IndexOfAny(new char[]{'\r','\n','\0'})<0;
    }
    static string Folder(IntPtr window,string kind){
        if(kind=="Progman"||kind=="WorkerW")return Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory);
        dynamic shell=Activator.CreateInstance(Type.GetTypeFromProgID("Shell.Application"));
        string result=null;
        foreach(dynamic view in shell.Windows()){
            if((long)view.HWND!=window.ToInt64())continue;
            string candidate=view.Document.Folder.Self.Path;
            if(result!=null && result!=candidate)return null;
            result=candidate;
        }
        return result;
    }
    static DataObject Packet(string content,StringCollection files){
        string encoded=Convert.ToBase64String(Encoding.UTF8.GetBytes(content));
        if(encoded.Length>60000)return null;
        var data=new DataObject();
        if(files!=null)data.SetFileDropList(files);
        data.SetText("NPD1:"+(files!=null?"C":"P")+":"+Guid.NewGuid().ToString("N")+":"+encoded);
        data.SetData("CanIncludeInClipboardHistory",new MemoryStream(new byte[4]));
        data.SetData("CanUploadToCloudClipboard",new MemoryStream(new byte[4]));
        return data;
    }
    void Send(bool copy){
        var window=GetForegroundWindow();
        var text=new StringBuilder(128);
        GetClassName(window,text,text.Capacity);
        string kind=text.ToString();
        if(kind!="CabinetWClass"&&kind!="ExploreWClass"&&kind!="Progman"&&kind!="WorkerW")return;
        StringCollection files=null;
        uint before=GetClipboardSequenceNumber();
        string content;
        if(copy){
            if(!Clipboard.ContainsFileDropList())return;
            files=Clipboard.GetFileDropList();
            if(files.Count==0||files.Count>512)return;
            var paths=new string[files.Count];
            files.CopyTo(paths,0);
            foreach(string p in paths) if(!Local(p))return;
            content=String.Join("\n",paths);
        }else{
            content=Folder(window,kind);
            if(!Local(content))return;
        }
        DataObject data=Packet(content,files);
        if(data!=null && GetClipboardSequenceNumber()==before && GetForegroundWindow()==window)
            Clipboard.SetDataObject(data,true,4,30);
    }
    void TrySend(bool copy){
        try{Send(copy);}
        catch(Exception){status.Text=L("Open a local Explorer folder and try again.","Gezgin'de yerel bir klasör açın ve tekrar deneyin.");}
    }
    protected override void WndProc(ref Message m){
        if(m.Msg==0x312 && active && (m.WParam.ToInt32()==23||m.WParam.ToInt32()==24)){
            // WM_HOTKEY may reach our message pump before Explorer handles Ctrl+C.
            settle.Stop();
            if(m.WParam.ToInt32()==23){
                pendingWindow=GetForegroundWindow();
                settle.Start();
            }else TrySend(false);
            return;
        }
        base.WndProc(ref m);
    }
    [STAThread] static int Main(string[] args){
        if(args.Length==1 && args[0]=="--self-test"){
            if(!Local(@"C:\Düğün")||Local(@"\\server\share")||Local("relative"))return 1;
            var files=new StringCollection { @"C:\Öğe\a.txt", @"C:\Öğe\b.zip" };
            string list=files[0]+"\n"+files[1];
            var copy=Packet(list,files);
            var fields=copy.GetText().Split(':');
            if(fields.Length!=4||fields[0]!="NPD1"||fields[1]!="C"||fields[2].Length!=32||
                Encoding.UTF8.GetString(Convert.FromBase64String(fields[3]))!=list)return 2;
            if(copy.GetFileDropList().Count!=2||copy.GetFileDropList()[1]!=files[1])return 3;
            var folder=Packet(@"C:\Öğe",null);
            if(folder.ContainsFileDropList()||!folder.GetText().StartsWith("NPD1:P:"))return 4;
            return Packet(new string('a',60001),null)==null?0:5;
        }
        Application.EnableVisualStyles();
        Application.Run(new Bridge());
        return 0;
    }
}
