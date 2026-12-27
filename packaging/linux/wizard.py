#!/usr/bin/env python3
"""Per-user GTK setup front end. The shell entry point also works without GTK."""
from pathlib import Path
import json
import locale
import os
import subprocess
import sys
import threading

try:
    import gi
    gi.require_version("Gtk", "3.0")
    from gi.repository import Gtk, Gdk, GdkPixbuf, GLib
except (ValueError, ImportError):
    sys.exit(77)

if not Gtk.init_check()[0]:
    sys.exit(77)

ROOT = Path(__file__).resolve().parent
RU = (locale.getlocale()[0] or os.environ.get("LANG","en")).lower().startswith('ru')
def tr(en,ru):return ru if RU else en

version=json.loads((ROOT/'bundle-manifest.json').read_text())['version']
script=["bash",str(ROOT/"install.sh")]
initial=sys.argv[sys.argv.index("--prefix")+1] if "--prefix" in sys.argv else subprocess.check_output(
    [*script,"--default-root"],text=True).rstrip("\n")

def size(value):
    unit=tr("GiB","ГиБ") if value>=1024**3 else tr("MiB","МиБ")
    return f"{value/(1024**3 if value>=1024**3 else 1024**2):.2f} {unit}"
css=b"""
window, #body { background: #212126; color: #f6f6f8; }
#body {padding: 30px 34px 26px;}
#footer {background: #19191e; border-top:1px solid #383840; padding: 16px 34px;}
label,checkbutton {color: #e9e9ef; font: 14px sans-serif;}
label#title {font: bold 23px sans-serif; color: #fff;}
label#version {font: 13px sans-serif; color:#bcbcc8;}
label#message {font: 15px sans-serif; color:#dfdfe7;}
label#status {font: 14px sans-serif; color:#c3bbff;}
label#error {font:14px sans-serif; color:#ffafa5;}
checkbutton check {border: 1px solid #898795; color:#fff; border-radius:4px; background:#29292e;}
checkbutton check:checked {background:#6952e5; border-color:#8870ff;}
button {padding: 5px 16px; border:1px solid #515157; border-radius:7px;
 background-image:none; background-color:#37373e; box-shadow:none; text-shadow:none;}
button label {color:#fff; text-shadow:none; font:bold 14px sans-serif;}
button:hover {background-color:#45454e;}
button#install {background-color:#6750de; border-color:#8772ec;}
button#install:hover {background-color:#7b61f3;}
button:disabled {opacity:0.55;}
entry {background:#15151a; color:#fff; border:1px solid #555563; padding:6px 9px; border-radius:7px;}
entry:focus {border-color:#9e89ff;}
#metrics {background:#2c2c34; padding:12px 16px; border-radius:10px;}
label#metric {font:bold 16px sans-serif; color:#fff;}
label#unit {font:12px sans-serif; color:#ceceda;}
"""
style=Gtk.CssProvider()
style.load_from_data(css)
Gtk.StyleContext.add_provider_for_screen(Gdk.Screen.get_default(),style,Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)


def label(text,name):
    widget=Gtk.Label(label=text, xalign=0)
    widget.set_name(name)
    widget.set_line_wrap(True)
    widget.set_max_width_chars(49)
    return widget


class Setup(Gtk.Window):
    def __init__(self):
        super().__init__(title=tr("Ekkya Studio Setup","Установка Ekkya Studio"))
        self.set_wmclass("ekkya-studio-setup","ru.ekkya.Studio.Setup")
        self.set_resizable(False)
        self.set_position(Gtk.WindowPosition.CENTER)
        self.set_default_size(592,-1)
        icon=ROOT/'share/presentation-studio.png'
        self.set_icon_from_file(str(icon))
        self.busy=False
        self.finished=False
        self.installed=False
        self.refresh_id=0
        self.connect("delete-event", lambda *_: self.busy)
        self.connect("destroy",Gtk.main_quit)
        self.connect("key-press-event",self.key)
        box=Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        self.add(box)
        body=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=14)
        body.set_name("body")
        box.pack_start(body,True,True,0)
        identity=Gtk.Box(spacing=18)
        body.pack_start(identity,False,False,0)
        art=GdkPixbuf.Pixbuf.new_from_file_at_scale(str(icon),66,66,True)
        identity.pack_start(Gtk.Image.new_from_pixbuf(art),False,False,0)
        heading=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=5)
        heading.set_valign(Gtk.Align.CENTER)
        heading.add(label("Ekkya Studio","title"))
        heading.add(label(tr("Editor and live presentation","Редактор и показ")+f"   ·   {version}","version"))
        identity.add(heading)
        self.message=label(tr(
            "Install the editor, media engine and separate display windows for your account. Existing presentations and preferences will stay in place.",
            "Редактор, медиадвижок и отдельные окна показа будут установлены для вашей учётной записи. Презентации и настройки сохранятся."
        ),"message")
        self.message.set_size_request(458,-1)
        body.add(self.message)
        self.destination=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=7)
        self.destination.add(label(tr("Installation folder","Папка установки"),"version"))
        path=Gtk.Box(spacing=8)
        self.path=Gtk.Entry()
        self.path.set_text(initial)
        self.path.set_width_chars(30)
        self.path.connect("changed",self.changed)
        path.pack_start(self.path,True,True,0)
        browse=Gtk.Button.new_with_label(tr("Browse…","Обзор…"))
        browse.connect("clicked",self.browse)
        path.add(browse)
        self.destination.add(path)
        body.add(self.destination)
        self.metrics=Gtk.Box(spacing=10,homogeneous=True)
        self.metrics.set_name("metrics")
        self.amounts=[]
        for title in [tr("Application","Программа"),tr("Free before","Свободно сейчас"),tr("Free after ≈","Останется ≈")]:
            column=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=4)
            column.add(label(title,"unit"))
            amount=label("—","metric")
            column.add(amount)
            self.amounts.append(amount)
            self.metrics.add(column)
        body.add(self.metrics)
        self.desktop=Gtk.CheckButton.new_with_label(tr("Add a desktop shortcut","Создать ярлык на рабочем столе"))
        self.desktop.set_active("--no-desktop" not in sys.argv)
        body.add(self.desktop)
        self.status=label(tr("No administrator password required","Пароль администратора не потребуется"),"status")
        self.status.set_size_request(458,-1)
        body.add(self.status)
        footer=Gtk.Box(spacing=12)
        footer.set_name("footer")
        box.pack_end(footer,False,False,0)
        self.act=Gtk.Button.new_with_label(tr("Install","Установить"))
        self.act.set_name("install")
        self.act.set_can_default(True)
        self.act.connect("clicked",self.start)
        self.cancel=Gtk.Button.new_with_label(tr("Cancel","Отмена"))
        self.cancel.connect("clicked",lambda *_: self.destroy())
        footer.pack_end(self.act,False,False,0)
        footer.pack_end(self.cancel,False,False,0)
        self.show_all()
        self.refresh()
        self.act.grab_default()
        self.act.grab_focus()

    def key(self,_widget,event):
        if event.keyval==Gdk.KEY_Escape and not self.busy:self.destroy()
        return False

    def browse(self,_button):
        picker=Gtk.FileChooserDialog(title=tr("Choose folder","Выберите папку"),transient_for=self,
                                     action=Gtk.FileChooserAction.SELECT_FOLDER)
        picker.add_buttons(tr("Cancel","Отмена"),Gtk.ResponseType.CANCEL,tr("Choose","Выбрать"),Gtk.ResponseType.OK)
        current=Path(os.path.expanduser(self.path.get_text()))
        if current.is_absolute():
            while not current.exists():current=current.parent
            picker.set_current_folder(str(current))
        if picker.run()==Gtk.ResponseType.OK:
            chosen=Path(picker.get_filename())
            try:
                if not (chosen/".presentation-studio-install").exists() and any(chosen.iterdir()):
                    chosen=chosen/"Ekkya Studio"
            except OSError: pass
            self.path.set_text(str(chosen))
        picker.destroy()

    def changed(self,_entry):
        self.act.set_sensitive(False)
        if self.refresh_id:GLib.source_remove(self.refresh_id)
        self.refresh_id=GLib.timeout_add(180,self.refresh)

    def refresh(self):
        self.refresh_id=0
        target=os.path.expanduser(self.path.get_text())
        self.act.set_sensitive(False)
        self.status.set_name("error")
        self.act.set_label(tr("Install","Установить"))
        self.message.set_text(tr("The editor and media engine will be installed for your account. Your library and settings stay in place.",
                                 "Установка для текущего пользователя. Презентации, переводы Библии и настройки сохранятся."))
        self.set_title(tr("Ekkya Studio Setup","Установка Ekkya Studio"))
        for field in self.amounts:field.set_text("—")
        if not target:
            self.status.set_text(tr("Choose an installation folder.","Выберите папку установки."))
            return False
        try:
            info=subprocess.run([*script,"--plan","--prefix",target],capture_output=True,text=True,timeout=8)
            if info.returncode:
                self.status.set_text(info.stderr.strip()[-300:])
                return False
            folder,old,new,action,required,available,temporary=info.stdout.splitlines()
            need,free,tmp=map(int,(required,available,temporary))
        except (ValueError,OSError,subprocess.SubprocessError):
            self.status.set_text(tr("Could not calculate available space.","Не удалось оценить свободное место."))
            return False
        if old:
            verb=tr("Update","Обновить") if action=="update" else tr("Reinstall","Переустановить")
            self.act.set_label(verb)
            self.set_title(verb+" Ekkya Studio")
            self.message.set_text(tr(f"Ekkya Studio {old} is installed. {verb} to {new}? Your library, translations and preferences will be kept.",
                f"Найдена Ekkya Studio {old}. Обновить до {new}? Библиотека, переводы и настройки сохранятся." if action=="update" else
                f"Версия {new} уже установлена. Переустановить программу с сохранением библиотеки и настроек?"))
        for widget,value in zip(self.amounts,(need,free+tmp,max(0,free+tmp-need))):
            widget.set_text(size(value))
        if free<need:
            self.status.set_text(tr("Not enough disk space. Free at least ","Недостаточно места. Освободите ещё ")+size(need-free))
            return False
        self.status.set_name("status")
        self.status.set_text(tr("The current release will remain available for rollback.","Текущая версия останется в папке предыдущих сборок.") if old else tr("No administrator password required","Пароль администратора не потребуется"))
        self.act.set_sensitive(True)
        return False

    def start(self,_):
        if self.finished:
            self.destroy()
            return
        if self.busy:return
        args=[*script,"--prefix",os.path.expanduser(self.path.get_text())]
        if not self.desktop.get_active():args.append("--no-desktop")
        self.busy=True
        for widget in (self.desktop,self.act,self.cancel,self.destination):widget.set_sensitive(False)
        self.status.set_name("status")
        self.status.set_text(tr("Installing the application…","Идёт установка приложения…"))
        def worker():
            try:
                proc=subprocess.run(args,capture_output=True,text=True)
                error=None if proc.returncode==0 else (proc.stderr or proc.stdout or str(proc.returncode))[-400:].strip()
            except OSError as e:error=str(e)
            GLib.idle_add(self.finish,error)
        threading.Thread(target=worker).start()

    def finish(self,error):
        self.busy=False
        self.act.set_sensitive(True)
        self.cancel.set_sensitive(True)
        if error:
            self.status.set_name("error")
            self.status.set_text(tr("Could not install. ","Установка не удалась. ")+error)
            self.desktop.set_sensitive(True)
            self.destination.set_sensitive(True)
            self.act.set_label(tr("Retry","Повторить"))
        else:
            self.finished=True
            self.installed=True
            self.message.set_text(tr("You can open Ekkya Studio from your applications menu. Find the included examples under Help → Load Sample Content.",
                                     "Откройте Ekkya Studio из меню приложений. Примеры доступны в меню «Справка» → «Загрузить пробный контент»."))
            self.desktop.hide()
            self.destination.hide()
            self.metrics.hide()
            self.cancel.hide()
            self.status.set_text(tr("Installation complete","Установка завершена"))
            self.act.set_label(tr("Done","Готово"))
        self.act.grab_focus()
        return False


if __name__=="__main__":
    wizard=Setup()
    Gtk.main()
