#import <UIKit/UIKit.h>

/// What Blood draws, over the whole screen, with UIKit's text view where Blood keeps room for it.
@interface PhoneView : UIView
@end

/// Called once for a view that Blood failed: everything it holds is of no use any more.
void phoneFailed(PhoneView *view);

/// How often that was within the last minute.
uint32_t phoneFaults(void);

/// For the UI tests: whether the app was started with this argument. Never in a release.
BOOL asked(NSString *option);
