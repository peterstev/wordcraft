#import <Foundation/Foundation.h>

#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>

int main(int argc, char **argv) {
    (void)argc;
    @autoreleasepool {
        NSString *support = NSSearchPathForDirectoriesInDomains(NSApplicationSupportDirectory, NSUserDomainMask, YES).firstObject;
        if (support == nil) {
            fputs("WordCraft could not find the user's Application Support folder.\n", stderr);
            return EXIT_FAILURE;
        }
        NSString *profile = [support stringByAppendingPathComponent:@"WordCraft-local"];
        if (setenv("WORDCRAFT_PROFILE_DIR", profile.fileSystemRepresentation, 0) != 0) {
            perror("WordCraft could not set the local profile");
            return EXIT_FAILURE;
        }

        NSString *executable = [NSBundle.mainBundle.bundlePath stringByAppendingPathComponent:@"Contents/MacOS/WordCraft"];
        argv[0] = (char *)executable.fileSystemRepresentation;
        execv(argv[0], argv);
        perror("WordCraft could not start");
        return EXIT_FAILURE;
    }
}
