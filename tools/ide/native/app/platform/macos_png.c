#include "platform.h"

#include <ImageIO/ImageIO.h>

#include <string.h>

bool platform_write_png(const unsigned char *rgba, int width, int height, size_t stride, const char *path)
{
    CGColorSpaceRef colors = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef context = CGBitmapContextCreate((void *)rgba, (size_t)width, (size_t)height,
        8, stride, colors, (uint32_t)kCGImageAlphaPremultipliedLast);
    CGImageRef picture = context ? CGBitmapContextCreateImage(context) : NULL;
    CFURLRef url = CFURLCreateFromFileSystemRepresentation(NULL, (const UInt8 *)path, (CFIndex)strlen(path), false);
    CGImageDestinationRef destination = url ?
        CGImageDestinationCreateWithURL(url, CFSTR("public.png"), 1, NULL) : NULL;
    bool written = false;
    if (destination && picture) {
        CGImageDestinationAddImage(destination, picture, NULL);
        written = CGImageDestinationFinalize(destination);
    }
    if (destination) CFRelease(destination);
    if (url) CFRelease(url);
    CGImageRelease(picture);
    CGContextRelease(context);
    CGColorSpaceRelease(colors);
    return written;
}
