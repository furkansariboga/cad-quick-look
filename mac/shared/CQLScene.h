#import <SceneKit/SceneKit.h>

#import "CQLModelLoader.h"

NS_ASSUME_NONNULL_BEGIN

// The surfaces, and the edges as a separate node (nil when there are none).
SCNNode *CQLMakeSurfaceNode(CQLLoadedModel *model);
SCNNode *_Nullable CQLMakeEdgeNode(CQLLoadedModel *model);

NS_ASSUME_NONNULL_END
