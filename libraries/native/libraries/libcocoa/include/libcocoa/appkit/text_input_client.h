#ifndef LIBCOCOA_APPKIT_TEXT_INPUT_CLIENT_H
#define LIBCOCOA_APPKIT_TEXT_INPUT_CLIENT_H

#ifdef __OBJC__
#import <AppKit/AppKit.h>

@interface LibcocoaTextInputClient : NSObject <NSTextInputClient>
@property(nonatomic, readonly) NSTextInputContext *textInputContext;
- (BOOL)handleEvent:(NSEvent *)event;
- (instancetype)init NS_UNAVAILABLE;
+ (instancetype)new NS_UNAVAILABLE;
@end
#endif

#endif
