#import <UIKit/UIKit.h>

/// What a page did, as `phone_page_did` in ios/host.blood takes it.
typedef enum { PageLoaded = 1, PageFailed, PageSaid, PageLink } PageDid;

/// A web page that an agent wrote, in what shows of its place. Nothing in here trusts it: it is loaded from memory and gets no network, no
/// files, no storage that outlives it and no window of its own.
@interface PageView : UIView
/// Another version loads it again.
@property(nonatomic, readonly) uint64_t version;
/// It scrolls by itself. Else what is around it does.
@property(nonatomic, readonly) BOOL scrolls;
/// Makes the next one ahead. WebKit takes as long for it as several frames, so this is for when nothing moves.
+ (void)prepareIn:(UIView *)view;
/// That one, which has shown nothing yet, or a new one.
+ (PageView *)pageWithScrolls:(BOOL)scrolls did:(void (^)(PageDid what, NSString *text))did;
- (instancetype)initWithScrolls:(BOOL)scrolls did:(void (^)(PageDid what, NSString *text))did;
- (void)show:(NSString *)html version:(uint64_t)version clear:(BOOL)clear;
/// Puts it there, of which `clip` shows.
- (void)place:(CGRect)rect clip:(CGRect)clip zoom:(CGFloat)zoom;
/// Calls the function `name` of the page, if it has one, now or as soon as it is loaded. `json` goes in as a value.
- (void)tell:(NSString *)name json:(NSString *)json;
/// The page as a PDF, or nil.
- (void)asPDF:(void (^)(NSData *pdf))done;
- (void)close;
@end

/// Whether a page may have `url` opened outside of it, `since` seconds after the user pressed something in it.
BOOL pageOpens(NSURL *url, NSTimeInterval since);
