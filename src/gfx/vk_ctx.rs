//! Vulkan-Basis: Instance, Surface (Xlib/Xcb/Wayland/Win32 via raw-window-handle),
//! Device, Queue, CommandPool, Buffer/Image-Helfer, Mipmap-Generator & Swapchain.

use ash::{khr, vk, Device, Entry, Instance};
use std::ffi::{CStr, CString};
use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use winit::window::Window;

pub struct GpuBuffer {
    pub buf: vk::Buffer,
    pub mem: vk::DeviceMemory,
    pub size: vk::DeviceSize,
}

impl GpuBuffer {
    pub unsafe fn destroy(&self, dev: &Device) {
        dev.destroy_buffer(self.buf, None);
        dev.free_memory(self.mem, None);
    }
}

pub struct GpuImage {
    pub img: vk::Image,
    pub mem: vk::DeviceMemory,
    pub view: vk::ImageView,
    pub width: u32,
    pub height: u32,
}

impl GpuImage {
    pub unsafe fn destroy(&self, dev: &Device) {
        dev.destroy_image_view(self.view, None);
        dev.destroy_image(self.img, None);
        dev.free_memory(self.mem, None);
    }
}

pub struct Swapchain {
    pub handle: vk::SwapchainKHR,
    pub format: vk::Format,
    pub extent: vk::Extent2D,
    pub images: Vec<vk::Image>,
    pub views: Vec<vk::ImageView>,
}

impl Swapchain {
    pub unsafe fn destroy(&self, ctx: &VkContext) {
        for &v in &self.views {
            ctx.device.destroy_image_view(v, None);
        }
        ctx.swapchain_loader.destroy_swapchain(self.handle, None);
    }
}

pub struct VkContext {
    pub _entry: Entry,
    pub instance: Instance,
    pub surface_loader: khr::surface::Instance,
    pub surface: vk::SurfaceKHR,
    pub physical_device: vk::PhysicalDevice,
    pub device: Device,
    pub swapchain_loader: khr::swapchain::Device,
    pub queue: vk::Queue,
    pub cmd_pool: vk::CommandPool,
    pub mem_props: vk::PhysicalDeviceMemoryProperties,
    pub depth_format: vk::Format,
}

impl VkContext {
    pub fn new(window: &Window) -> Self {
        unsafe {
            let entry = Entry::load().expect("Vulkan-Bibliothek (libvulkan.so / vulkan-1.dll) konnte nicht geladen werden");
            let disp_handle = window.display_handle().expect("display_handle fehlgeschlagen").as_raw();
            let win_handle = window.window_handle().expect("window_handle fehlgeschlagen").as_raw();

            let mut inst_exts = vec![khr::surface::NAME.as_ptr()];
            match disp_handle {
                #[cfg(unix)]
                RawDisplayHandle::Xlib(_) => inst_exts.push(khr::xlib_surface::NAME.as_ptr()),
                #[cfg(unix)]
                RawDisplayHandle::Xcb(_) => inst_exts.push(khr::xcb_surface::NAME.as_ptr()),
                #[cfg(unix)]
                RawDisplayHandle::Wayland(_) => inst_exts.push(khr::wayland_surface::NAME.as_ptr()),
                #[cfg(windows)]
                RawDisplayHandle::Windows(_) => inst_exts.push(khr::win32_surface::NAME.as_ptr()),
                _ => panic!("Nicht unterstütztes Display-Handle für Vulkan-Surface"),
            }

            let app_name = CString::new("Peckventure 3D").unwrap();
            let engine_name = CString::new("PeckVK").unwrap();
            let app_info = vk::ApplicationInfo::default()
                .application_name(&app_name)
                .application_version(vk::make_api_version(0, 2, 1, 1))
                .engine_name(&engine_name)
                .engine_version(vk::make_api_version(0, 1, 0, 0))
                .api_version(vk::API_VERSION_1_2);

            let inst_info = vk::InstanceCreateInfo::default()
                .application_info(&app_info)
                .enabled_extension_names(&inst_exts);

            let instance = entry
                .create_instance(&inst_info, None)
                .expect("Vulkan Instance konnte nicht erstellt werden");

            let surface_loader = khr::surface::Instance::new(&entry, &instance);
            let surface = create_surface(&entry, &instance, disp_handle, win_handle);

            let pdevs = instance
                .enumerate_physical_devices()
                .expect("Keine Vulkan-GPUs gefunden");

            let mut chosen: Option<(vk::PhysicalDevice, u32, i32)> = None;
            for pd in pdevs {
                let props = instance.get_physical_device_properties(pd);
                let qprops = instance.get_physical_device_queue_family_properties(pd);
                let qf = qprops.iter().enumerate().find(|(i, q)| {
                    q.queue_flags.contains(vk::QueueFlags::GRAPHICS)
                        && surface_loader
                            .get_physical_device_surface_support(pd, *i as u32, surface)
                            .unwrap_or(false)
                });
                let Some((qfi, _)) = qf else { continue; };
                let score = match props.device_type {
                    vk::PhysicalDeviceType::DISCRETE_GPU => 1000,
                    vk::PhysicalDeviceType::INTEGRATED_GPU => 500,
                    vk::PhysicalDeviceType::VIRTUAL_GPU => 200,
                    _ => 100,
                };
                if chosen.map_or(true, |c| score > c.2) {
                    chosen = Some((pd, qfi as u32, score));
                }
            }
            let (physical_device, queue_family, _) =
                chosen.expect("Keine geeignete Vulkan-GPU mit Graphics+Present-Queue gefunden");

            let pdev_props = instance.get_physical_device_properties(physical_device);
            let dev_name = CStr::from_ptr(pdev_props.device_name.as_ptr()).to_string_lossy();
            eprintln!("Vulkan GPU: {dev_name} (API {}.{})", vk::api_version_major(pdev_props.api_version), vk::api_version_minor(pdev_props.api_version));

            let q_prio = [1.0f32];
            let q_info = vk::DeviceQueueCreateInfo::default()
                .queue_family_index(queue_family)
                .queue_priorities(&q_prio);
            let dev_exts = [khr::swapchain::NAME.as_ptr()];
            let features = vk::PhysicalDeviceFeatures::default();
            let dev_info = vk::DeviceCreateInfo::default()
                .queue_create_infos(std::slice::from_ref(&q_info))
                .enabled_extension_names(&dev_exts)
                .enabled_features(&features);

            let device = instance
                .create_device(physical_device, &dev_info, None)
                .expect("Vulkan Logical Device fehlgeschlagen");
            let swapchain_loader = khr::swapchain::Device::new(&instance, &device);
            let queue = device.get_device_queue(queue_family, 0);

            let pool_info = vk::CommandPoolCreateInfo::default()
                .queue_family_index(queue_family)
                .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER);
            let cmd_pool = device
                .create_command_pool(&pool_info, None)
                .expect("CommandPool fehlgeschlagen");

            let mem_props = instance.get_physical_device_memory_properties(physical_device);
            let depth_format = pick_depth_format(&instance, physical_device);

            Self {
                _entry: entry,
                instance,
                surface_loader,
                surface,
                physical_device,
                device,
                swapchain_loader,
                queue,
                cmd_pool,
                mem_props,
                depth_format,
            }
        }
    }

    pub fn create_swapchain(&self, width: u32, height: u32, old: vk::SwapchainKHR) -> Swapchain {
        unsafe {
            let caps = self
                .surface_loader
                .get_physical_device_surface_capabilities(self.physical_device, self.surface)
                .expect("surface capabilities fehlgeschlagen");
            let formats = self
                .surface_loader
                .get_physical_device_surface_formats(self.physical_device, self.surface)
                .expect("surface formats fehlgeschlagen");
            let present_modes = self
                .surface_loader
                .get_physical_device_surface_present_modes(self.physical_device, self.surface)
                .expect("present modes fehlgeschlagen");

            // UNORM bevorzugen, damit unser existentes sRGB pow(1/2.2) + UI exakt wie in OpenGL aussehen
            let surf_fmt = formats
                .iter()
                .copied()
                .find(|f| f.format == vk::Format::B8G8R8A8_UNORM && f.color_space == vk::ColorSpaceKHR::SRGB_NONLINEAR)
                .or_else(|| formats.iter().copied().find(|f| f.format == vk::Format::R8G8B8A8_UNORM && f.color_space == vk::ColorSpaceKHR::SRGB_NONLINEAR))
                .unwrap_or(formats[0]);

            let present_mode = if present_modes.contains(&vk::PresentModeKHR::FIFO) {
                vk::PresentModeKHR::FIFO
            } else {
                present_modes[0]
            };

            let extent = if caps.current_extent.width != u32::MAX {
                caps.current_extent
            } else {
                vk::Extent2D {
                    width: width.clamp(caps.min_image_extent.width, caps.max_image_extent.width),
                    height: height.clamp(caps.min_image_extent.height, caps.max_image_extent.height),
                }
            };

            let mut img_count = caps.min_image_count + 1;
            if caps.max_image_count > 0 {
                img_count = img_count.min(caps.max_image_count);
            }

            let sc_info = vk::SwapchainCreateInfoKHR::default()
                .surface(self.surface)
                .min_image_count(img_count)
                .image_format(surf_fmt.format)
                .image_color_space(surf_fmt.color_space)
                .image_extent(extent)
                .image_array_layers(1)
                .image_usage(vk::ImageUsageFlags::COLOR_ATTACHMENT)
                .image_sharing_mode(vk::SharingMode::EXCLUSIVE)
                .pre_transform(caps.current_transform)
                .composite_alpha(vk::CompositeAlphaFlagsKHR::OPAQUE)
                .present_mode(present_mode)
                .clipped(true)
                .old_swapchain(old);

            let handle = self
                .swapchain_loader
                .create_swapchain(&sc_info, None)
                .expect("Swapchain konnte nicht erstellt werden");
            let images = self
                .swapchain_loader
                .get_swapchain_images(handle)
                .expect("Swapchain Images fehlgeschlagen");
            let views = images
                .iter()
                .map(|&img| {
                    let vinfo = vk::ImageViewCreateInfo::default()
                        .image(img)
                        .view_type(vk::ImageViewType::TYPE_2D)
                        .format(surf_fmt.format)
                        .subresource_range(vk::ImageSubresourceRange {
                            aspect_mask: vk::ImageAspectFlags::COLOR,
                            base_mip_level: 0,
                            level_count: 1,
                            base_array_layer: 0,
                            layer_count: 1,
                        });
                    self.device.create_image_view(&vinfo, None).unwrap()
                })
                .collect();

            Swapchain { handle, format: surf_fmt.format, extent, images, views }
        }
    }

    pub fn find_memory_type(&self, type_bits: u32, req: vk::MemoryPropertyFlags) -> u32 {
        for i in 0..self.mem_props.memory_type_count {
            if (type_bits & (1 << i)) != 0 && self.mem_props.memory_types[i as usize].property_flags.contains(req) {
                return i;
            }
        }
        panic!("Kein passender Vulkan-Speichertyp gefunden ({req:?})");
    }

    pub fn create_buffer(&self, size: vk::DeviceSize, usage: vk::BufferUsageFlags, props: vk::MemoryPropertyFlags) -> GpuBuffer {
        unsafe {
            let info = vk::BufferCreateInfo::default()
                .size(size.max(16))
                .usage(usage)
                .sharing_mode(vk::SharingMode::EXCLUSIVE);
            let buf = self.device.create_buffer(&info, None).expect("create_buffer fehlgeschlagen");
            let req = self.device.get_buffer_memory_requirements(buf);
            let mem_type = self.find_memory_type(req.memory_type_bits, props);
            let alloc = vk::MemoryAllocateInfo::default()
                .allocation_size(req.size)
                .memory_type_index(mem_type);
            let mem = self.device.allocate_memory(&alloc, None).expect("allocate_memory fehlgeschlagen");
            self.device.bind_buffer_memory(buf, mem, 0).unwrap();
            GpuBuffer { buf, mem, size: size.max(16) }
        }
    }

    pub fn upload_device_buffer(&self, data: &[u8], usage: vk::BufferUsageFlags) -> GpuBuffer {
        unsafe {
            let size = data.len().max(16) as vk::DeviceSize;
            let staging = self.create_buffer(
                size,
                vk::BufferUsageFlags::TRANSFER_SRC,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            );
            let ptr = self.device.map_memory(staging.mem, 0, size, vk::MemoryMapFlags::empty()).unwrap() as *mut u8;
            if !data.is_empty() {
                std::ptr::copy_nonoverlapping(data.as_ptr(), ptr, data.len());
            }
            self.device.unmap_memory(staging.mem);

            let dst = self.create_buffer(
                size,
                usage | vk::BufferUsageFlags::TRANSFER_DST,
                vk::MemoryPropertyFlags::DEVICE_LOCAL,
            );
            self.immediate_submit(|dev, cmd| {
                let region = vk::BufferCopy { src_offset: 0, dst_offset: 0, size };
                dev.cmd_copy_buffer(cmd, staging.buf, dst.buf, &[region]);
            });
            staging.destroy(&self.device);
            dst
        }
    }

    pub fn create_image(
        &self,
        width: u32,
        height: u32,
        layers: u32,
        mip_levels: u32,
        format: vk::Format,
        usage: vk::ImageUsageFlags,
        aspect: vk::ImageAspectFlags,
        view_type: vk::ImageViewType,
    ) -> GpuImage {
        unsafe {
            let info = vk::ImageCreateInfo::default()
                .image_type(vk::ImageType::TYPE_2D)
                .format(format)
                .extent(vk::Extent3D { width: width.max(1), height: height.max(1), depth: 1 })
                .mip_levels(mip_levels)
                .array_layers(layers)
                .samples(vk::SampleCountFlags::TYPE_1)
                .tiling(vk::ImageTiling::OPTIMAL)
                .usage(usage)
                .sharing_mode(vk::SharingMode::EXCLUSIVE)
                .initial_layout(vk::ImageLayout::UNDEFINED);
            let img = self.device.create_image(&info, None).expect("create_image fehlgeschlagen");
            let req = self.device.get_image_memory_requirements(img);
            let mem_type = self.find_memory_type(req.memory_type_bits, vk::MemoryPropertyFlags::DEVICE_LOCAL);
            let alloc = vk::MemoryAllocateInfo::default()
                .allocation_size(req.size)
                .memory_type_index(mem_type);
            let mem = self.device.allocate_memory(&alloc, None).expect("image allocate_memory fehlgeschlagen");
            self.device.bind_image_memory(img, mem, 0).unwrap();
            let vinfo = vk::ImageViewCreateInfo::default()
                .image(img)
                .view_type(view_type)
                .format(format)
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: aspect,
                    base_mip_level: 0,
                    level_count: mip_levels,
                    base_array_layer: 0,
                    layer_count: layers,
                });
            let view = self.device.create_image_view(&vinfo, None).unwrap();
            GpuImage { img, mem, view, width: width.max(1), height: height.max(1) }
        }
    }

    pub fn upload_image_2d(&self, width: u32, height: u32, format: vk::Format, rgba: &[u8]) -> GpuImage {
        let img = self.create_image(
            width,
            height,
            1,
            1,
            format,
            vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED,
            vk::ImageAspectFlags::COLOR,
            vk::ImageViewType::TYPE_2D,
        );
        self.write_image_2d(&img, vk::ImageLayout::UNDEFINED, rgba);
        img
    }

    pub fn write_image_2d(&self, img: &GpuImage, old_layout: vk::ImageLayout, rgba: &[u8]) {
        unsafe {
            let size = rgba.len() as vk::DeviceSize;
            let staging = self.create_buffer(
                size,
                vk::BufferUsageFlags::TRANSFER_SRC,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            );
            let ptr = self.device.map_memory(staging.mem, 0, size, vk::MemoryMapFlags::empty()).unwrap() as *mut u8;
            std::ptr::copy_nonoverlapping(rgba.as_ptr(), ptr, rgba.len());
            self.device.unmap_memory(staging.mem);

            self.immediate_submit(|dev, cmd| {
                barrier_image(
                    dev, cmd, img.img, old_layout, vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                    vk::ImageAspectFlags::COLOR, 0, 1, 0, 1,
                );
                let region = vk::BufferImageCopy {
                    buffer_offset: 0,
                    buffer_row_length: 0,
                    buffer_image_height: 0,
                    image_subresource: vk::ImageSubresourceLayers {
                        aspect_mask: vk::ImageAspectFlags::COLOR,
                        mip_level: 0,
                        base_array_layer: 0,
                        layer_count: 1,
                    },
                    image_offset: vk::Offset3D { x: 0, y: 0, z: 0 },
                    image_extent: vk::Extent3D { width: img.width, height: img.height, depth: 1 },
                };
                dev.cmd_copy_buffer_to_image(cmd, staging.buf, img.img, vk::ImageLayout::TRANSFER_DST_OPTIMAL, &[region]);
                barrier_image(
                    dev, cmd, img.img, vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                    vk::ImageAspectFlags::COLOR, 0, 1, 0, 1,
                );
            });
            staging.destroy(&self.device);
        }
    }

    pub fn upload_image_2d_array_mipmapped(&self, width: u32, height: u32, layers: u32, format: vk::Format, rgba: &[u8]) -> GpuImage {
        let mip_levels = (width.max(height) as f32).log2().floor() as u32 + 1;
        let img = self.create_image(
            width,
            height,
            layers,
            mip_levels,
            format,
            vk::ImageUsageFlags::TRANSFER_SRC | vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED,
            vk::ImageAspectFlags::COLOR,
            vk::ImageViewType::TYPE_2D_ARRAY,
        );
        unsafe {
            let size = rgba.len() as vk::DeviceSize;
            let staging = self.create_buffer(
                size,
                vk::BufferUsageFlags::TRANSFER_SRC,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            );
            let ptr = self.device.map_memory(staging.mem, 0, size, vk::MemoryMapFlags::empty()).unwrap() as *mut u8;
            std::ptr::copy_nonoverlapping(rgba.as_ptr(), ptr, rgba.len());
            self.device.unmap_memory(staging.mem);

            self.immediate_submit(|dev, cmd| {
                barrier_image(
                    dev, cmd, img.img, vk::ImageLayout::UNDEFINED, vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                    vk::ImageAspectFlags::COLOR, 0, mip_levels, 0, layers,
                );
                let region = vk::BufferImageCopy {
                    buffer_offset: 0,
                    buffer_row_length: 0,
                    buffer_image_height: 0,
                    image_subresource: vk::ImageSubresourceLayers {
                        aspect_mask: vk::ImageAspectFlags::COLOR,
                        mip_level: 0,
                        base_array_layer: 0,
                        layer_count: layers,
                    },
                    image_offset: vk::Offset3D { x: 0, y: 0, z: 0 },
                    image_extent: vk::Extent3D { width, height, depth: 1 },
                };
                dev.cmd_copy_buffer_to_image(cmd, staging.buf, img.img, vk::ImageLayout::TRANSFER_DST_OPTIMAL, &[region]);

                // GPU Mipmap-Kette per Blit über alle Array-Layer
                let mut mw = width as i32;
                let mut mh = height as i32;
                for m in 1..mip_levels {
                    barrier_image(
                        dev, cmd, img.img, vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                        vk::ImageAspectFlags::COLOR, m - 1, 1, 0, layers,
                    );
                    let nw = (mw / 2).max(1);
                    let nh = (mh / 2).max(1);
                    let blit = vk::ImageBlit {
                        src_subresource: vk::ImageSubresourceLayers {
                            aspect_mask: vk::ImageAspectFlags::COLOR,
                            mip_level: m - 1,
                            base_array_layer: 0,
                            layer_count: layers,
                        },
                        src_offsets: [vk::Offset3D { x: 0, y: 0, z: 0 }, vk::Offset3D { x: mw, y: mh, z: 1 }],
                        dst_subresource: vk::ImageSubresourceLayers {
                            aspect_mask: vk::ImageAspectFlags::COLOR,
                            mip_level: m,
                            base_array_layer: 0,
                            layer_count: layers,
                        },
                        dst_offsets: [vk::Offset3D { x: 0, y: 0, z: 0 }, vk::Offset3D { x: nw, y: nh, z: 1 }],
                    };
                    dev.cmd_blit_image(
                        cmd,
                        img.img, vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                        img.img, vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                        &[blit],
                        vk::Filter::LINEAR,
                    );
                    barrier_image(
                        dev, cmd, img.img, vk::ImageLayout::TRANSFER_SRC_OPTIMAL, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                        vk::ImageAspectFlags::COLOR, m - 1, 1, 0, layers,
                    );
                    mw = nw;
                    mh = nh;
                }
                barrier_image(
                    dev, cmd, img.img, vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                    vk::ImageAspectFlags::COLOR, mip_levels - 1, 1, 0, layers,
                );
            });
            staging.destroy(&self.device);
        }
        img
    }

    pub fn create_sampler(
        &self,
        mag: vk::Filter,
        min: vk::Filter,
        mip: vk::SamplerMipmapMode,
        addr: vk::SamplerAddressMode,
        max_lod: f32,
    ) -> vk::Sampler {
        unsafe {
            let info = vk::SamplerCreateInfo::default()
                .mag_filter(mag)
                .min_filter(min)
                .mipmap_mode(mip)
                .address_mode_u(addr)
                .address_mode_v(addr)
                .address_mode_w(addr)
                .max_lod(max_lod);
            self.device.create_sampler(&info, None).unwrap()
        }
    }

    pub fn create_shader_module(&self, spv_bytes: &[u8]) -> vk::ShaderModule {
        assert_eq!(spv_bytes.len() % 4, 0, "SPIR-V Länge muss durch 4 teilbar sein");
        let words: Vec<u32> = spv_bytes
            .chunks_exact(4)
            .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect();
        let info = vk::ShaderModuleCreateInfo::default().code(&words);
        unsafe { self.device.create_shader_module(&info, None).expect("create_shader_module fehlgeschlagen") }
    }

    pub fn immediate_submit<F: FnOnce(&Device, vk::CommandBuffer)>(&self, f: F) {
        unsafe {
            let alloc = vk::CommandBufferAllocateInfo::default()
                .command_pool(self.cmd_pool)
                .level(vk::CommandBufferLevel::PRIMARY)
                .command_buffer_count(1);
            let cmd = self.device.allocate_command_buffers(&alloc).unwrap()[0];
            let begin = vk::CommandBufferBeginInfo::default()
                .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
            self.device.begin_command_buffer(cmd, &begin).unwrap();
            f(&self.device, cmd);
            self.device.end_command_buffer(cmd).unwrap();
            let sub = vk::SubmitInfo::default().command_buffers(std::slice::from_ref(&cmd));
            let fence = self.device.create_fence(&vk::FenceCreateInfo::default(), None).unwrap();
            self.device.queue_submit(self.queue, &[sub], fence).unwrap();
            self.device.wait_for_fences(&[fence], true, u64::MAX).unwrap();
            self.device.destroy_fence(fence, None);
            self.device.free_command_buffers(self.cmd_pool, &[cmd]);
        }
    }
}

impl Drop for VkContext {
    fn drop(&mut self) {
        unsafe {
            let _ = self.device.device_wait_idle();
            self.device.destroy_command_pool(self.cmd_pool, None);
            self.device.destroy_device(None);
            self.surface_loader.destroy_surface(self.surface, None);
            self.instance.destroy_instance(None);
        }
    }
}

unsafe fn create_surface(
    entry: &Entry,
    instance: &Instance,
    disp: RawDisplayHandle,
    win: RawWindowHandle,
) -> vk::SurfaceKHR {
    match (disp, win) {
        #[cfg(unix)]
        (RawDisplayHandle::Xlib(d), RawWindowHandle::Xlib(w)) => {
            let loader = khr::xlib_surface::Instance::new(entry, instance);
            let info = vk::XlibSurfaceCreateInfoKHR::default()
                .dpy(d.display.map(|p| p.as_ptr() as *mut _).unwrap_or(std::ptr::null_mut()))
                .window(w.window);
            loader.create_xlib_surface(&info, None).expect("Xlib Vulkan Surface fehlgeschlagen")
        }
        #[cfg(unix)]
        (RawDisplayHandle::Xcb(d), RawWindowHandle::Xcb(w)) => {
            let loader = khr::xcb_surface::Instance::new(entry, instance);
            let info = vk::XcbSurfaceCreateInfoKHR::default()
                .connection(d.connection.map(|p| p.as_ptr() as *mut _).unwrap_or(std::ptr::null_mut()))
                .window(w.window.get());
            loader.create_xcb_surface(&info, None).expect("Xcb Vulkan Surface fehlgeschlagen")
        }
        #[cfg(unix)]
        (RawDisplayHandle::Wayland(d), RawWindowHandle::Wayland(w)) => {
            let loader = khr::wayland_surface::Instance::new(entry, instance);
            let info = vk::WaylandSurfaceCreateInfoKHR::default()
                .display(d.display.as_ptr() as *mut _)
                .surface(w.surface.as_ptr() as *mut _);
            loader.create_wayland_surface(&info, None).expect("Wayland Vulkan Surface fehlgeschlagen")
        }
        #[cfg(windows)]
        (RawDisplayHandle::Windows(_), RawWindowHandle::Win32(w)) => {
            let loader = khr::win32_surface::Instance::new(entry, instance);
            let info = vk::Win32SurfaceCreateInfoKHR::default()
                .hinstance(w.hinstance.map(|h| h.get()).unwrap_or(0))
                .hwnd(w.hwnd.get());
            loader.create_win32_surface(&info, None).expect("Win32 Vulkan Surface fehlgeschlagen")
        }
        _ => panic!("Unpassende Display-/Window-Handle-Kombination für Vulkan-Surface"),
    }
}

fn pick_depth_format(instance: &Instance, pdev: vk::PhysicalDevice) -> vk::Format {
    let candidates = [vk::Format::D32_SFLOAT, vk::Format::D24_UNORM_S8_UINT, vk::Format::D32_SFLOAT_S8_UINT];
    for fmt in candidates {
        let props = unsafe { instance.get_physical_device_format_properties(pdev, fmt) };
        if props.optimal_tiling_features.contains(vk::FormatFeatureFlags::DEPTH_STENCIL_ATTACHMENT)
            && props.optimal_tiling_features.contains(vk::FormatFeatureFlags::SAMPLED_IMAGE)
        {
            return fmt;
        }
    }
    vk::Format::D32_SFLOAT
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn barrier_image(
    dev: &Device,
    cmd: vk::CommandBuffer,
    image: vk::Image,
    old_layout: vk::ImageLayout,
    new_layout: vk::ImageLayout,
    aspect: vk::ImageAspectFlags,
    base_mip: u32,
    level_count: u32,
    base_layer: u32,
    layer_count: u32,
) {
    let (src_access, src_stage) = match old_layout {
        vk::ImageLayout::UNDEFINED => (vk::AccessFlags::empty(), vk::PipelineStageFlags::TOP_OF_PIPE),
        vk::ImageLayout::TRANSFER_DST_OPTIMAL => (vk::AccessFlags::TRANSFER_WRITE, vk::PipelineStageFlags::TRANSFER),
        vk::ImageLayout::TRANSFER_SRC_OPTIMAL => (vk::AccessFlags::TRANSFER_READ, vk::PipelineStageFlags::TRANSFER),
        vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL => (vk::AccessFlags::SHADER_READ, vk::PipelineStageFlags::FRAGMENT_SHADER),
        _ => (vk::AccessFlags::MEMORY_WRITE, vk::PipelineStageFlags::ALL_COMMANDS),
    };
    let (dst_access, dst_stage) = match new_layout {
        vk::ImageLayout::TRANSFER_DST_OPTIMAL => (vk::AccessFlags::TRANSFER_WRITE, vk::PipelineStageFlags::TRANSFER),
        vk::ImageLayout::TRANSFER_SRC_OPTIMAL => (vk::AccessFlags::TRANSFER_READ, vk::PipelineStageFlags::TRANSFER),
        vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL | vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL => (vk::AccessFlags::SHADER_READ, vk::PipelineStageFlags::FRAGMENT_SHADER),
        _ => (vk::AccessFlags::MEMORY_READ | vk::AccessFlags::MEMORY_WRITE, vk::PipelineStageFlags::ALL_COMMANDS),
    };
    let b = vk::ImageMemoryBarrier::default()
        .old_layout(old_layout)
        .new_layout(new_layout)
        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .image(image)
        .subresource_range(vk::ImageSubresourceRange {
            aspect_mask: aspect,
            base_mip_level: base_mip,
            level_count,
            base_array_layer: base_layer,
            layer_count,
        })
        .src_access_mask(src_access)
        .dst_access_mask(dst_access);
    dev.cmd_pipeline_barrier(cmd, src_stage, dst_stage, vk::DependencyFlags::empty(), &[], &[], &[b]);
}
