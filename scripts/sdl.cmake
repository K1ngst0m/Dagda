include("${CMAKE_CURRENT_LIST_DIR}/sdl-present.cmake")

# Dagda creates this translation unit in its deferred presentation fix.
# On discrete GPUs, DEVICE_LOCAL | HOST_VISIBLE can be a small separate
# heap. SDL 3.4.22 treats DEVICE_LOCAL as a preference when selecting a
# buffer type but fails the upload if that heap is full.
function(dagda_sdl_buffers)
    set(file "${CMAKE_CURRENT_BINARY_DIR}/SDL_render_vulkan.c")
    file(READ "${file}" source)
    set(allocate "result = vkAllocateMemory(rendererData->device, &memoryAllocateInfo, NULL, &bufferOut->deviceMemory);")
    set(retry [=[
    if (result == VK_ERROR_OUT_OF_DEVICE_MEMORY) {
        // Dagda: allow a mapped upload on another compatible heap.
        const VkPhysicalDeviceMemoryProperties *props = &rendererData->physicalDeviceMemoryProperties;
        const uint32_t failedHeap = props->memoryTypes[memoryTypeIndex].heapIndex;
        for (uint32_t i = 0; i < props->memoryTypeCount; ++i) {
            if ((memoryRequirements.memoryTypeBits & (1u << i)) &&
                props->memoryTypes[i].heapIndex != failedHeap &&
                (props->memoryTypes[i].propertyFlags & requiredMemoryProps) == requiredMemoryProps) {
                memoryAllocateInfo.memoryTypeIndex = i;
                result = vkAllocateMemory(rendererData->device, &memoryAllocateInfo, NULL, &bufferOut->deviceMemory);
                if (result != VK_ERROR_OUT_OF_DEVICE_MEMORY) {
                    break;
                }
            }
        }
    }]=])
    string(REPLACE "${allocate}" "${allocate}\n${retry}" fixed "${source}")
    if(fixed STREQUAL source)
        message(FATAL_ERROR "Review SDL Vulkan buffer allocation before updating SDL")
    endif()
    file(WRITE "${file}" "${fixed}")
endfunction()
cmake_language(DEFER CALL dagda_sdl_buffers)
