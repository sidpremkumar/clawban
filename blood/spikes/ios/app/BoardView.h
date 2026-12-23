#import <UIKit/UIKit.h>

/// The board: Blood draws it, UIKit owns the text field, the scrolling and the canvas. Main thread only.
@interface BoardView : UIView
/// Scrolls up and down by itself for some seconds, for measuring.
- (void)scrollByItselfFor:(NSTimeInterval)seconds;
@end
