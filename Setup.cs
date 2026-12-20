
using System;
using System.IO;
using System.IO.Compression;
using System.Reflection;
using System.Windows.Forms;
using Microsoft.Win32;
[assembly:AssemblyTitle("Cielata Setup")]
[assembly:AssemblyVersion("0.4.1.0")]
class Setup {
    const string Key = @"Software\Microsoft\Windows\CurrentVersion\Uninstall\Cielata";
    static readonly string[] Files = {"cielata.exe","libmpv-2.dll","CREDITS.txt"};
    static void Install(string root){
        Directory.CreateDirectory(root);
        using(var stream=Assembly.GetExecutingAssembly().GetManifestResourceStream("payload"))
        using(var zip=new ZipArchive(stream,ZipArchiveMode.Read)){
            foreach(string name in Files){
                var item=zip.GetEntry(name);
                if(item==null)throw new InvalidDataException("Missing "+name);
                string path=Path.Combine(root,name);
                string temp=path+"."+Guid.NewGuid()+".tmp";
                try{
                    item.ExtractToFile(temp);
                    if(File.Exists(path)) File.Replace(temp,path,null);
                    else File.Move(temp,path);
                }finally{if(File.Exists(temp))File.Delete(temp);}
            }
        }
    }
    [STAThread] static int Main(string[] args){
        bool test=args.Length==1 && args[0]=="--self-test";
        try{
            if(test){
                var temp=Path.Combine(Path.GetTempPath(),"CielataTest-"+Guid.NewGuid());
                Install(temp);
                var data=Directory.CreateDirectory(Path.Combine(temp,"Data"));
                var probe=Path.Combine(data.FullName,"test.txt");
                File.WriteAllText(probe,"keep");
                Install(temp);
                if(File.ReadAllText(probe)!="keep")return 2;
                foreach(var f in Files)File.Delete(Path.Combine(temp,f));
                File.Delete(probe);data.Delete();Directory.Delete(temp);return 0;
            }
            var root=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"Programs","Cielata");
            var shortcut=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Programs),"Cielata.lnk");
            var exe=Path.Combine(root,"cielata.exe");
            var setup=Path.Combine(root,"Uninstall.exe");
            bool remove=args.Length==1 && args[0]=="--uninstall";
            var prompt=remove?"Remove Cielata? Your Data folder will be kept.":"Install Cielata for your Windows account? Close Cielata before continuing. Existing app files will be replaced and your Data folder will be kept.";
            if(MessageBox.Show(prompt+"\n\n"+root,"Cielata",MessageBoxButtons.OKCancel,MessageBoxIcon.Information)!=DialogResult.OK)return 0;
            if(remove){
                foreach(string f in Files)File.Delete(Path.Combine(root,f));
                File.Delete(shortcut);
                Registry.CurrentUser.DeleteSubKey(Key,false);
                MessageBox.Show("Cielata removed. You may delete Uninstall.exe after this window closes. Your Data folder remains in "+root,"Cielata");return 0;
            }
            Install(root);
            File.Copy(Assembly.GetExecutingAssembly().Location,setup,true);
            dynamic shell=Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell"));
            dynamic link=shell.CreateShortcut(shortcut);
            link.TargetPath=exe;link.WorkingDirectory=root;link.IconLocation=exe+",0";link.Save();
            using(var reg=Registry.CurrentUser.CreateSubKey(Key)){
                reg.SetValue("DisplayName","Cielata");reg.SetValue("DisplayVersion","0.4.1");
                reg.SetValue("DisplayIcon",exe);reg.SetValue("InstallLocation",root);
                reg.SetValue("UninstallString","\""+setup+"\" --uninstall");
            }
            MessageBox.Show("Cielata is ready. Open it from the Start menu.","Cielata");return 0;
        }catch(Exception ex){if(!test)MessageBox.Show(ex.Message,"Cielata Setup");return 1;}
    }
}