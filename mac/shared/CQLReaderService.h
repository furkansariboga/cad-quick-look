#import <Foundation/Foundation.h>

NS_ASSUME_NONNULL_BEGIN

// Lets the XPC service in this bundle read STEP, IGES and BREP files. It gives up
// after `maxSeconds` per file; 0 stands for a limit that depends on the size.
void CQLUseReaderService(NSTimeInterval maxSeconds);

NS_ASSUME_NONNULL_END
