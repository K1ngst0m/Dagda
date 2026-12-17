# Backport the SDL main branch's Vulkan render-finished semaphore indexing
# to bundled SDL 3.4.22. The order of acquired images need not be cyclic.
# Generate the translation unit in the build tree, leaving Cargo sources intact.
function(dagda_sdl_present)
    set(dir "${CMAKE_CURRENT_SOURCE_DIR}/src/render/vulkan")
    set(file "${dir}/SDL_render_vulkan.c")
    set(old "renderingFinishedSemaphores[rendererData->currentCommandBufferIndex]")
    set(new "renderingFinishedSemaphores[rendererData->currentSwapchainImageIndex]")
    file(READ "${file}" source)
    string(REPLACE "${old}" "${new}" fixed "${source}")
    if(fixed STREQUAL source)
        return()
    endif()
    # Only the shared presenter opts in. A Vulkan loader returns NULL for
    # a device extension entry point when the extension was not enabled.
    if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
        set(timing [=[
#if defined(VK_GOOGLE_display_timing) && defined(CLOCK_MONOTONIC)
        SDL_PropertiesID props = SDL_GetRendererProperties(renderer);
        VkPresentTimeGOOGLE stamp = { 0 };
        VkPresentTimesInfoGOOGLE timing = { VK_STRUCTURE_TYPE_PRESENT_TIMES_INFO_GOOGLE, NULL, 1, &stamp };
        if (SDL_GetBooleanProperty(props, "dagda.measure_present", false)) {
            PFN_vkGetPastPresentationTimingGOOGLE past = (PFN_vkGetPastPresentationTimingGOOGLE)
                vkGetDeviceProcAddr(rendererData->device, "vkGetPastPresentationTimingGOOGLE");
            struct timespec now;
            Uint32 lag = 0;
            if (past && clock_gettime(CLOCK_MONOTONIC, &now) == 0) {
                // Vulkan returns this opaque ID alongside the display time.
                // Microsecond differences survive a 32-bit wrap.
                stamp.presentID = (Uint32)((Uint64)now.tv_sec * 1000000 + now.tv_nsec / 1000);
                presentInfo.pNext = &timing;
                VkPastPresentationTimingGOOGLE samples[8];
                Uint32 count = SDL_arraysize(samples);
                VkResult status = past(rendererData->device, rendererData->swapchain, &count, samples);
                if ((status == VK_SUCCESS || status == VK_INCOMPLETE) && count) {
                    VkPastPresentationTimingGOOGLE last = samples[count - 1];
                    if (last.actualPresentTime) {
                        lag = (Uint32)(last.actualPresentTime / 1000) - last.presentID;
                    }
                }
            }
            SDL_SetNumberProperty(props, "dagda.present_us", lag);
        }
#endif
        result = vkQueuePresentKHR(rendererData->presentQueue, &presentInfo);]=])
        string(REPLACE "result = vkQueuePresentKHR(rendererData->presentQueue, &presentInfo);" "${timing}" fixed "${fixed}")
        string(PREPEND fixed "#include <time.h>\n")
    endif()
    set(copy "${CMAKE_CURRENT_BINARY_DIR}/SDL_render_vulkan.c")
    file(WRITE "${copy}" "/* Modified by Dagda to index present semaphores by swapchain image. */\n${fixed}")
    set_source_files_properties("${copy}" PROPERTIES INCLUDE_DIRECTORIES "${dir}")
    set_source_files_properties("${file}" PROPERTIES HEADER_FILE_ONLY ON)
    foreach(target SDL3-static SDL3-shared)
        if(TARGET ${target})
            target_sources(${target} PRIVATE "${copy}")
        endif()
    endforeach()
endfunction()
cmake_language(DEFER CALL dagda_sdl_present)
