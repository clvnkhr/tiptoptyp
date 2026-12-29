// Blood UI exposes its final render pass to C only. The editor supplies
// the shader, clip, uniforms and height plane. Keep all simulation and
// input decisions on the Blood side. This hook owns no window or layer.
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#import <math.h>
#import <stdatomic.h>

typedef void (*TTPostPass)(void *,void *,void *,void *,uint32_t,uint32_t,float);
extern void blood_mac_set_post_pass(uint64_t,TTPostPass,void *);

@interface TTOptics : NSObject {
@public
    float params[24];
    NSMutableData *samples;
    NSString *source;
    id<MTLTexture> tile;
    id<MTLRenderPipelineState> pipeline;
    uint64_t encoded;
    atomic_uint_fast64_t caret;
    id<MTLBuffer> upload;
}
@end
@implementation TTOptics
@end

// Warm the immutable program off the input and render threads. Every
// window using a given device shares a pipeline, never a height field.
@interface TTRefractionProgram : NSObject
@property (atomic) id<MTLRenderPipelineState> pipeline;
@end
@implementation TTRefractionProgram
@end

static TTRefractionProgram *TTProgram(id<MTLDevice> device, MTLPixelFormat format, NSString *code) {
    if (!device) return nil;
    static NSMutableDictionary<NSString *, TTRefractionProgram *> *programs;
    @synchronized (TTRefractionProgram.class) {
        NSString *key = [NSString stringWithFormat:@"%llu/%lu", device.registryID, (unsigned long)format];
        TTRefractionProgram *program = programs[key];
        if (program) return program;
        if (!programs) programs = [NSMutableDictionary new];
        programs[key] = program = [TTRefractionProgram new];
        dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
            NSError *error = nil;
            id<MTLLibrary> library = [device newLibraryWithSource:code options:nil error:&error];
            MTLRenderPipelineDescriptor *d = [MTLRenderPipelineDescriptor new];
            d.vertexFunction = [library newFunctionWithName:@"ttt_tile"];
            d.fragmentFunction = [library newFunctionWithName:@"ttt_refract"];
            d.colorAttachments[0].pixelFormat = format;
            if (d.vertexFunction && d.fragmentFunction)
                program.pipeline = [device newRenderPipelineStateWithDescriptor:d error:&error];
            if (!program.pipeline) NSLog(@"tiptoptyp Metal refraction unavailable: %@", error.localizedDescription);
        });
        return program;
    }
}

void ttt_prime_lens(const uint8_t *code, size_t size) {
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        NSString *shader = [[NSString alloc] initWithBytes:code length:size encoding:NSUTF8StringEncoding];
        if (shader.length) TTProgram(MTLCreateSystemDefaultDevice(), MTLPixelFormatBGRA8Unorm_sRGB, shader);
    });
}

static void TTRefract(void *context, void *device, void *command, void *texture,
                      uint32_t w, uint32_t h, float scale) {
    TTOptics *state = (__bridge TTOptics *)context;
    id<MTLDevice> gpu = (__bridge id<MTLDevice>)device;
    id<MTLCommandBuffer> cb = (__bridge id<MTLCommandBuffer>)command;
    id<MTLTexture> target = (__bridge id<MTLTexture>)texture;
    if (!w || !h || !target || target.framebufferOnly || !gpu || !cb) return;
    @synchronized (state) {
        if (!state->pipeline || state->pipeline.device != gpu) {
            state->pipeline = TTProgram(gpu, target.pixelFormat, state->source).pipeline;
            if (!state->pipeline) return;
        }
        float *p = state->params;
        const float sx = (float)target.width/w, sy = (float)target.height/h;
        const float x = fmaxf(0, floorf(p[0]*sx)), y = fmaxf(0, floorf(p[1]*sy));
        const float x1 = fminf(target.width, ceilf(p[2]*sx)), y1 = fminf(target.height, ceilf(p[3]*sy));
        if (x1 <= x || y1 <= y || x1-x > 4096 || y1-y > 4096) return;
        const NSUInteger width = x1-x, height = y1-y;
        // Keep the input frame in point coordinates for offscreen replay.
        float uniforms[24];
        memcpy(uniforms, p, sizeof(uniforms));
        uint64_t caret = atomic_load(&state->caret);
        memcpy(&uniforms[20], &caret, sizeof(caret));
        uniforms[0] = x; uniforms[1] = y; uniforms[2] = sx; uniforms[3] = sy;
        if (!state->tile || state->tile.device != gpu || state->tile.width < width ||
            state->tile.height < height || state->tile.pixelFormat != target.pixelFormat) {
            MTLTextureDescriptor *d = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:target.pixelFormat
                width:(width+127)&~127UL height:(height+127)&~127UL mipmapped:NO];
            d.storageMode = MTLStorageModePrivate;
            d.usage = MTLTextureUsageRenderTarget;
            state->tile = [gpu newTextureWithDescriptor:d];
        }
        if (!state->tile) return;
        // The command buffer retains an immutable upload while the next
        // input can replace the CPU plane. No readback or GPU wait.
        if (!state->upload || state->upload.device != gpu) {
            state->upload = [gpu newBufferWithBytes:state->samples.bytes
                length:state->samples.length options:MTLResourceStorageModeShared];
        }
        id<MTLBuffer> field = state->upload;
        if (!field) return;
        MTLRenderPassDescriptor *pass = [MTLRenderPassDescriptor renderPassDescriptor];
        pass.colorAttachments[0].texture = state->tile;
        pass.colorAttachments[0].loadAction = MTLLoadActionDontCare;
        pass.colorAttachments[0].storeAction = MTLStoreActionStore;
        id<MTLRenderCommandEncoder> enc = [cb renderCommandEncoderWithDescriptor:pass];
        if (!enc) return;
        [enc setRenderPipelineState:state->pipeline];
        [enc setScissorRect:(MTLScissorRect){0,0,width,height}];
        [enc setFragmentTexture:target atIndex:0];
        [enc setFragmentBuffer:field offset:0 atIndex:0];
        [enc setFragmentBytes:uniforms length:sizeof(uniforms) atIndex:1];
        [enc drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
        [enc endEncoding];
        id<MTLBlitCommandEncoder> blit = [cb blitCommandEncoder];
        if (!blit) return;
        [blit copyFromTexture:state->tile sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake(0,0,0)
                   sourceSize:MTLSizeMake(width,height,1) toTexture:target destinationSlice:0 destinationLevel:0
            destinationOrigin:MTLOriginMake(x,y,0)];
        [blit endEncoding];
        state->encoded++;
    }
}

// Accessed only by the UI owner. Blood UI serializes registration and
// teardown against the render callback, so releasing its context is safe.
static NSMutableDictionary<NSNumber *,TTOptics *> *optics;
// A key repeat only moves the protected caret in the last surface.
// Publish both coordinates at once without waiting on a render callback.
static void TTMoveFocus(TTOptics *state, float x, float y) {
    float xy[] = { x, y };
    uint64_t bits;
    memcpy(&bits, xy, sizeof(bits));
    atomic_store(&state->caret, bits);
}
void ttt_lens_caret(uint64_t host, float x, float y) {
    TTOptics *state = optics[@(host)];
    if (state && isfinite(x) && isfinite(y)) TTMoveFocus(state, x, y);
}

uint64_t ttt_lens(uint64_t host, const uint8_t *code, size_t ncode, const float *layout, size_t nlayout,
                  const float *field, size_t count) {
    if (!host) return 0;
    TTOptics *state = optics[@(host)];
    if (!nlayout) {
        if (state) {
            blood_mac_set_post_pass(host, NULL, NULL);
            [optics removeObjectForKey:@(host)];
        }
        return 0;
    }
    if (nlayout != 24 || count < 9 || count > 65536 || ncode > 65536) return 0;
    for (size_t i = 0; i < nlayout; ++i) if (!isfinite(layout[i])) return 0;
    if (layout[6] < 3 || layout[7] < 3 || truncf(layout[6]) != layout[6] ||
        truncf(layout[7]) != layout[7] || layout[6]*layout[7] != count || layout[8] < 1) return 0;
    BOOL first = !state;
    if (first) {
        if (!optics) optics = [NSMutableDictionary new];
        state = [TTOptics new];
        state->source = [[NSString alloc] initWithBytes:code length:ncode encoding:NSUTF8StringEncoding];
        if (!state->source.length) return 0;
        state->samples = [NSMutableData dataWithLength:count*sizeof(float)];
        optics[@(host)] = state;
    }
    uint64_t result;
    @synchronized (state) {
        memcpy(state->params, layout, sizeof(state->params));
        state->samples.length = count*sizeof(float);
        memcpy(state->samples.mutableBytes, field, state->samples.length);
        result = state->encoded+1;
        state->upload = nil;
        TTMoveFocus(state, layout[20], layout[21]);
    }
    if (first) blood_mac_set_post_pass(host, TTRefract, (__bridge void *)state);
    return result;
}
