// Canvas pages stay offline, and open links only on a click. Each page of the Mac app and of the iPhone app has this rule before it loads anything.
#import <WebKit/WebKit.h>

/// Makes it, and says why when it can't be made.
static void make_ahead(void (^then)(WKContentRuleList *list, NSError *error)) {
    // A folder of its own: where two programs make it in one, it fails now and then. WebKit keeps the file open, so the folder can go.
    NSURL *folder = [NSURL fileURLWithPath:[NSTemporaryDirectory() stringByAppendingPathComponent:NSUUID.UUID.UUIDString] isDirectory:YES];
    [[WKContentRuleListStore storeWithURL:folder] compileContentRuleListForIdentifier:@"ahead"
        encodedContentRuleList:@"[{\"trigger\":{\"url-filter\":\".*\",\"resource-type\":[\"ping\"]},\"action\":{\"type\":\"block\"}}]"
        completionHandler:^(WKContentRuleList *list, NSError *error) {
            [NSFileManager.defaultManager removeItemAtURL:folder error:nil];
            then(list, error);
        }];
}
