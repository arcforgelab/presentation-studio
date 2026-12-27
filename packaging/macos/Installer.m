// Universal macOS 13+ Studio installer. The signed app is inside the installer
// bundle so that Gatekeeper's App Translocation cannot separate them.
#import <Cocoa/Cocoa.h>
#import <sys/stat.h>
#import <sys/statvfs.h>

static NSString *const productID=@"ru.ekkya.Studio";
static NSString *const productName=@"Ekkya Studio.app";
static NSString *const preference=@"StudioInstallFolder";
static BOOL russian;
static NSString *L(NSString *en,NSString *ru) { return russian ? ru : en; }

static NSTextField *label(NSView *view,NSString *s,NSRect rect,CGFloat size,NSFontWeight weight){
    NSTextField *v=[NSTextField labelWithString:s];
    v.frame=rect;
    v.font=[NSFont systemFontOfSize:size weight:weight];
    v.maximumNumberOfLines=0;
    v.lineBreakMode=NSLineBreakByWordWrapping;
    v.cell.wraps=YES;
    [view addSubview:v];
    return v;
}
static NSButton *button(NSView *view,NSString *s,id target,SEL action,NSRect rect){
    NSButton *v=[NSButton buttonWithTitle:s target:target action:action];
    v.bezelStyle=NSBezelStyleRounded;
    v.frame=rect;
    [view addSubview:v];
    return v;
}
static NSString *spaceString(int64_t value){
    return [NSByteCountFormatter stringFromByteCount:value countStyle:NSByteCountFormatterCountStyleFile];
}
static int64_t treeSize(NSURL *root){
    NSFileManager *fm=NSFileManager.defaultManager;
    __block BOOL ok=YES;
    NSDirectoryEnumerator *files=[fm enumeratorAtURL:root includingPropertiesForKeys:@[NSURLIsRegularFileKey,NSURLFileSizeKey]
        options:0 errorHandler:^BOOL(NSURL *url,NSError *e){ok=NO;return NO;}];
    if (!files) return -1;
    int64_t size=0;
    for (NSURL *file in files){
        NSNumber *regular=nil,*bytes=nil;
        if(![file getResourceValue:&regular forKey:NSURLIsRegularFileKey error:nil])return -1;
        if(!regular.boolValue)continue;
        if(![file getResourceValue:&bytes forKey:NSURLFileSizeKey error:nil])return -1;
        size+=bytes.longLongValue;
    }
    return ok ? size : -1;
}
static BOOL isLink(NSURL *location){
    struct stat attributes;
    return !lstat(location.fileSystemRepresentation,&attributes)&&S_ISLNK(attributes.st_mode);
}
static NSString *installedVersion(NSURL *app){
    if (isLink(app))return nil;
    NSURL *plist=[app URLByAppendingPathComponent:@"Contents/Info.plist"];
    if(isLink(plist))return nil;
    NSDictionary *info=[NSDictionary dictionaryWithContentsOfURL:plist error:nil];
    if(![info[@"CFBundleIdentifier"] isEqual:productID])return nil;
    NSString *version=info[@"CFBundleShortVersionString"];
    if(![version isKindOfClass:NSString.class] || [version rangeOfString:@"^[0-9]+[.][0-9]+[.][0-9]+$" options:NSRegularExpressionSearch].location==NSNotFound)return nil;
    return version;
}
static BOOL running(NSURL *target){
    for(NSRunningApplication *app in NSWorkspace.sharedWorkspace.runningApplications) {
        if([app.bundleURL.URLByResolvingSymlinksInPath.path isEqual:target.URLByResolvingSymlinksInPath.path])return YES;
        if([app.executableURL.path hasPrefix:[target.path stringByAppendingString:@"/"]])return YES;
    }
    return NO;
}

@interface Setup : NSObject <NSApplicationDelegate,NSWindowDelegate>
@property(strong) NSWindow *window;
@property(strong) NSURL *source,*folder,*target;
@property(copy) NSString *version,*old;
@property(strong) NSTextField *subtitle,*message,*size,*before,*after,*status,*path;
@property(strong) NSButton *choose,*install,*cancel;
@property(strong) NSProgressIndicator *progress;
@property int64_t need;
@property BOOL busy,finished;
@end

@implementation Setup
- (void)applicationDidFinishLaunching:(NSNotification *)note {
    NSFileManager *fm=NSFileManager.defaultManager;
    self.source=[NSBundle.mainBundle.resourceURL URLByAppendingPathComponent:productName];
    self.version=installedVersion(self.source);
    self.need=treeSize(self.source);
    NSURL *user=[NSURL fileURLWithPath:[NSHomeDirectory() stringByAppendingPathComponent:@"Applications"] isDirectory:YES];
    NSURL *shared=[NSURL fileURLWithPath:@"/Applications" isDirectory:YES];
    NSString *saved=[NSUserDefaults.standardUserDefaults stringForKey:preference];
    NSMutableArray *folders=[NSMutableArray array];
    if(saved.isAbsolutePath)[folders addObject:[NSURL fileURLWithPath:saved isDirectory:YES]];
    [folders addObjectsFromArray:@[shared,user]];
    self.folder=[fm isWritableFileAtPath:shared.path] ? shared : user;
    for(NSURL *folder in folders){
        if(installedVersion([folder URLByAppendingPathComponent:productName])){self.folder=folder;break;}
    }
    self.window=[[NSWindow alloc] initWithContentRect:NSMakeRect(0,0,630,464)
        styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskClosable|NSWindowStyleMaskMiniaturizable
        backing:NSBackingStoreBuffered defer:NO];
    self.window.title=L(@"Ekkya Studio Setup",@"Установка Ekkya Studio");
    self.window.titlebarAppearsTransparent=YES;
    self.window.releasedWhenClosed=NO;
    self.window.delegate=self;
    NSView *v=self.window.contentView;
    NSImageView *icon=[[NSImageView alloc] initWithFrame:NSMakeRect(27,373,76,76)];
    icon.image=NSApp.applicationIconImage;
    icon.imageScaling=NSImageScaleProportionallyUpOrDown;
    [v addSubview:icon];
    label(v,@"Ekkya Studio",NSMakeRect(116,404,470,36),27,NSFontWeightBold);
    self.subtitle=label(v,@"",NSMakeRect(117,376,478,25),14,NSFontWeightMedium);
    self.subtitle.textColor=NSColor.secondaryLabelColor;
    self.message=label(v,@"",NSMakeRect(34,309,562,52),15,NSFontWeightRegular);
    label(v,L(@"Install in",@"Папка установки"),NSMakeRect(34,276,560,22),14,NSFontWeightSemibold);
    self.path=label(v,@"",NSMakeRect(34,243,424,23),14,NSFontWeightRegular);
    self.path.selectable=YES;
    self.path.cell.wraps=NO;
    self.path.lineBreakMode=NSLineBreakByTruncatingMiddle;
    self.choose=button(v,L(@"Choose…",@"Выбрать…"),self,@selector(browse:),NSMakeRect(467,237,134,34));
    NSBox *box=[[NSBox alloc] initWithFrame:NSMakeRect(34,143,562,75)];
    box.boxType=NSBoxCustom;box.borderWidth=0;box.cornerRadius=12;box.fillColor=NSColor.controlBackgroundColor;
    [v addSubview:box];
    NSArray *titles=@[L(@"Application",@"Программа"),L(@"Free now",@"Свободно сейчас"),L(@"Free after ≈",@"Останется ≈")];
    for(int i=0;i<3;i++){
        NSTextField *title=label(v,titles[i],NSMakeRect(50+181*i,182,169,24),12,NSFontWeightRegular);
        title.textColor=NSColor.secondaryLabelColor;
        NSTextField *value=label(v,@"—",NSMakeRect(50+181*i,154,169,28),18,NSFontWeightSemibold);
        if(i==0)self.size=value;else if(i==1)self.before=value;else self.after=value;
    }
    self.status=label(v,@"",NSMakeRect(34,80,562,48),13,NSFontWeightRegular);
    self.progress=[[NSProgressIndicator alloc] initWithFrame:NSMakeRect(34,66,562,8)];
    self.progress.indeterminate=YES;
    self.progress.hidden=YES;
    [v addSubview:self.progress];
    self.cancel=button(v,L(@"Cancel",@"Отмена"),self,@selector(cancel:),NSMakeRect(287,17,135,36));
    self.cancel.keyEquivalent=@"\033";
    self.install=button(v,L(@"Install",@"Установить"),self,@selector(start:),NSMakeRect(419,17,183,36));
    self.install.keyEquivalent=@"\r";
    self.install.bezelColor=[NSColor colorWithSRGBRed:.32 green:.27 blue:.9 alpha:1];
    [self refresh];
    [self.window center];
    [self.window makeKeyAndOrderFront:nil];
    [NSApp activateIgnoringOtherApps:YES];
}
- (void)fail:(NSString *)message {
    self.status.textColor=NSColor.systemRedColor;
    self.status.stringValue=message;
    self.install.enabled=NO;
}
- (void)refresh {
    NSFileManager *fm=NSFileManager.defaultManager;
    self.target=[self.folder URLByAppendingPathComponent:productName isDirectory:YES];
    self.path.stringValue=self.folder.path;
    self.path.toolTip=self.target.path;
    self.old=installedVersion(self.target);
    self.subtitle.stringValue=[NSString stringWithFormat:@"%@   ·   macOS 13+   ·   Apple silicon / Intel",self.version?:@"—"];
    self.message.stringValue=L(@"Install the editor and media engine. Presentations, Bibles and preferences stay on this Mac.",
        @"Установите редактор и медиадвижок. Презентации, переводы Библии и настройки останутся на этом Mac.");
    self.install.title=L(@"Install",@"Установить");
    self.install.enabled=YES;
    self.status.textColor=NSColor.secondaryLabelColor;
    self.status.stringValue=L(@"Choose a destination folder or keep the suggested one.",
        @"Можно выбрать другую папку или оставить предложенную.");
    self.before.stringValue=self.after.stringValue=@"—";
    if(!self.version||self.need<=0||![fm isExecutableFileAtPath:[self.source.path stringByAppendingPathComponent:@"Contents/MacOS/presenter"]]){
        [self fail:L(@"The disk image is incomplete.",@"Образ установщика неполный.")];return;
    }
    self.size.stringValue=spaceString(self.need);
    if([self.folder.path hasPrefix:[NSBundle.mainBundle.bundlePath stringByAppendingString:@"/"]]||
       [[self.folder.path.pathExtension lowercaseString] isEqual:@"app"]||isLink(self.target)||
       ([fm fileExistsAtPath:self.target.path]&&!self.old)){
        [self fail:L(@"Choose a different folder. An unrelated app or link is in the way.",@"В папке находится другой объект с таким именем. Выберите другую папку.")];return;
    }
    int64_t replaced=0;
    if(self.old){
        NSComparisonResult result=[self.old compare:self.version options:NSNumericSearch];
        if(result==NSOrderedDescending){
            [self fail:L(@"A newer version is installed.",@"Установлена более новая версия.")];return;
        }
        BOOL update=result==NSOrderedAscending;
        self.install.title=update ? L(@"Update",@"Обновить") : L(@"Reinstall",@"Переустановить");
        self.message.stringValue=[NSString stringWithFormat:update ?
            L(@"Ekkya Studio %@ is installed. Update to %@? Your library and settings will be preserved.",
              @"Найдена Ekkya Studio %@. Обновить до %@? Библиотека и настройки сохранятся.") :
            L(@"Version %@ is already installed. Reinstall it and keep your library and settings?",
              @"Версия %@ уже установлена. Переустановить программу с сохранением библиотеки и настроек?"),self.old,self.version];
        self.status.stringValue=L(@"Stop the show and quit Studio before updating.",@"Перед обновлением остановите показ и закройте Studio.");
        replaced=MAX(0,treeSize(self.target));
    }
    NSURL *probe=self.folder;
    while(![fm fileExistsAtPath:probe.path]&&probe.path.length>1)probe=probe.URLByDeletingLastPathComponent;
    struct statvfs fs;
    if(statvfs(probe.fileSystemRepresentation,&fs)!=0){
        [self fail:L(@"Unable to read free space.",@"Не удалось узнать свободное место.")];return;
    }
    int64_t available=(int64_t)fs.f_bavail*fs.f_frsize;
    self.before.stringValue=spaceString(available);
    self.after.stringValue=spaceString(MAX(0,available-self.need+replaced));
    if(![fm isWritableFileAtPath:probe.path]){
        [self fail:L(@"This folder is read-only. Choose a writable folder in your home directory.",
                     @"Нет прав на запись. Выберите доступную папку в домашнем каталоге.")];return;
    }
    if(available<self.need){
        [self fail:L(@"Not enough free space to stage the installation.",@"Недостаточно места для копирования программы.")];return;
    }
}
- (void)browse:(id)sender {
    NSOpenPanel *panel=NSOpenPanel.openPanel;
    panel.canChooseDirectories=YES;
    panel.canChooseFiles=NO;
    panel.canCreateDirectories=YES;
    panel.allowsMultipleSelection=NO;
    panel.directoryURL=self.folder;
    panel.prompt=L(@"Select folder",@"Выбрать папку");
    [panel beginSheetModalForWindow:self.window completionHandler:^(NSModalResponse result){
        if(result==NSModalResponseOK&&panel.URL.isFileURL){
            self.folder=panel.URL.URLByResolvingSymlinksInPath;
            [self refresh];
        }
    }];
}
- (void)start:(id)sender {
    if(self.busy)return;
    if(self.finished){[NSApp terminate:nil];return;}
    [self refresh];
    if(!self.install.enabled)return;
    if(self.old&&running(self.target)){
        self.status.textColor=NSColor.systemRedColor;
        self.status.stringValue=L(@"Studio is running. Close it and try again.",@"Studio запущена. Закройте её и повторите.");
        return;
    }
    self.busy=YES;
    self.install.enabled=self.choose.enabled=self.cancel.enabled=NO;
    self.progress.hidden=NO;
    [self.progress startAnimation:nil];
    self.status.stringValue=L(@"Copying and verifying the application…",@"Копирование и проверка приложения…");
    NSURL *source=self.source,*folder=self.folder,*target=self.target;
    NSString *prior=self.old,*version=self.version;
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED,0),^{
        NSFileManager *fm=NSFileManager.defaultManager;
        NSError *err=nil;
        NSURL *temp=[folder URLByAppendingPathComponent:[NSString stringWithFormat:@".ekkya-%@.app",NSUUID.UUID.UUIDString]];
        BOOL ok=[fm createDirectoryAtURL:folder withIntermediateDirectories:YES attributes:nil error:&err]&&
                [fm copyItemAtURL:source toURL:temp error:&err];
        if(ok)ok=[installedVersion(temp) isEqual:version]&&treeSize(temp)==self.need;
        if(ok&&prior){
            ok=[installedVersion(target) isEqual:prior]&&!running(target)&&
                [fm replaceItemAtURL:target withItemAtURL:temp backupItemName:nil
                    options:NSFileManagerItemReplacementUsingNewMetadataOnly resultingItemURL:nil error:&err];
        }else if(ok)ok=[fm moveItemAtURL:temp toURL:target error:&err];
        if(!ok)[fm removeItemAtURL:temp error:nil];
        dispatch_async(dispatch_get_main_queue(),^{
            self.busy=NO;
            [self.progress stopAnimation:nil];
            self.progress.hidden=YES;
            self.install.enabled=self.cancel.enabled=YES;
            if(ok){
                [NSUserDefaults.standardUserDefaults setObject:folder.path forKey:preference];
                self.finished=YES;
                self.choose.hidden=self.cancel.hidden=YES;
                self.message.stringValue=L(@"Ekkya Studio is ready. You can now eject the disk image.",
                                           @"Ekkya Studio установлена. Теперь можно извлечь образ диска.");
                self.status.stringValue=target.path;
                self.install.title=L(@"Done",@"Готово");
                [NSWorkspace.sharedWorkspace activateFileViewerSelectingURLs:@[target]];
            }else{
                self.choose.enabled=YES;
                self.status.textColor=NSColor.systemRedColor;
                self.status.stringValue=err.localizedDescription?:L(@"Installation stopped. Check the destination and try again.",
                      @"Установка остановлена. Проверьте папку и повторите.");
            }
        });
    });
}
- (BOOL)windowShouldClose:(id)sender {return !self.busy;}
- (NSApplicationTerminateReply)applicationShouldTerminate:(NSApplication *)sender {return self.busy?NSTerminateCancel:NSTerminateNow;}
- (BOOL)applicationShouldTerminateAfterLastWindowClosed:(NSApplication *)sender {return YES;}
- (void)cancel:(id)sender {if(!self.busy)[NSApp terminate:nil];}
@end
int main(int argc,const char **argv){
    @autoreleasepool {
        russian=[NSLocale.preferredLanguages.firstObject hasPrefix:@"ru"];
        NSApplication *app=NSApplication.sharedApplication;
        [app setActivationPolicy:NSApplicationActivationPolicyRegular];
        __attribute__((objc_precise_lifetime)) Setup *delegate=[Setup new];
        app.delegate=delegate;
        [app run];
    }
    return 0;
}
