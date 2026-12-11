import { describe, expect, it } from 'vitest';

import { formatCountdown, formatDateTime, formatRating, formatVnd } from './format';
import {
  normalizeCoupon,
  validateCoupon,
  validateEmail,
  validateImageUrl,
  validateIntRange,
  validateLength,
  validatePassword,
  validatePhone,
} from './validation';
import { safeNext } from '../app/guards';
import { errorMessage } from './errors';
import { ApiError } from '../api/client';

describe('format', () => {
  it('formats integer VND with vi-VN grouping', () => {
    expect(formatVnd(199000)).toBe('199.000 ₫');
    expect(formatVnd(0)).toBe('0 ₫');
    expect(formatVnd(1_000_000_000)).toBe('1.000.000.000 ₫');
  });

  it('formats timestamps in Vietnam time', () => {
    expect(formatDateTime('2026-03-01T17:30:00Z')).toBe('02/03/2026 00:30');
  });

  it('formats ratings with a comma decimal', () => {
    expect(formatRating(4.5)).toBe('4,5');
  });

  it('formats countdowns', () => {
    expect(formatCountdown(65_000)).toBe('01:05');
    expect(formatCountdown(-5)).toBe('00:00');
    expect(formatCountdown(3_660_000)).toBe('1 giờ 01 phút');
  });
});

describe('validation mirrors server rules', () => {
  it('email', () => {
    expect(validateEmail('buyer@example.com')).toBeNull();
    expect(validateEmail('  buyer@example.com ')).toBeNull();
    expect(validateEmail('buyer@')).not.toBeNull();
    expect(validateEmail('a b@example.com')).not.toBeNull();
  });

  it('password is 8-128 characters', () => {
    expect(validatePassword('1234567')).not.toBeNull();
    expect(validatePassword('12345678')).toBeNull();
    expect(validatePassword('x'.repeat(128))).toBeNull();
    expect(validatePassword('x'.repeat(129))).not.toBeNull();
  });

  it('counts characters, not UTF-16 units', () => {
    expect(validateLength('Tiếng Việt', 1, 10)).toBeNull();
    expect(validateLength('   ', 1, 10)).not.toBeNull();
  });

  it('Vietnamese phone numbers', () => {
    expect(validatePhone('0912345678')).toBeNull();
    expect(validatePhone('+84912345678')).toBeNull();
    expect(validatePhone('091 234.5678')).toBeNull();
    expect(validatePhone('12345')).not.toBeNull();
  });

  it('integer ranges reject decimals and out-of-range values', () => {
    expect(validateIntRange('100', 0, 100)).toBeNull();
    expect(validateIntRange('100.5', 0, 1000)).not.toBeNull();
    expect(validateIntRange('101', 0, 100)).not.toBeNull();
  });

  it('coupon codes', () => {
    expect(normalizeCoupon(' welcome10 ')).toBe('WELCOME10');
    expect(validateCoupon('welcome10')).toBeNull();
    expect(validateCoupon('')).toBeNull();
    expect(validateCoupon('AB')).not.toBeNull();
    expect(validateCoupon('BAD CODE')).not.toBeNull();
  });

  it('image URLs must be https or site-relative', () => {
    expect(validateImageUrl('https://images.example.com/a.jpg')).toBeNull();
    expect(validateImageUrl('/img/placeholder/default.svg')).toBeNull();
    expect(validateImageUrl('http://insecure.example.com/a.jpg')).not.toBeNull();
    expect(validateImageUrl('//evil.example.com/a.jpg')).not.toBeNull();
    expect(validateImageUrl('javascript:alert(1)')).not.toBeNull();
    expect(validateImageUrl('/a"onerror=x.svg')).not.toBeNull();
  });
});

describe('safeNext prevents open redirects', () => {
  it.each([
    [null, '/'],
    ['/cart', '/cart'],
    ['https://evil.example.com', '/'],
    ['//evil.example.com', '/'],
    ['/\\evil.example.com', '/'],
  ])('%s -> %s', (input, expected) => {
    expect(safeNext(input)).toBe(expected);
  });
});

describe('errorMessage', () => {
  it('maps error codes to Vietnamese messages', () => {
    expect(errorMessage(new ApiError(409, 'OUT_OF_STOCK', 'x', null, 'r', null))).toBe('Một số sản phẩm không đủ hàng.');
    expect(errorMessage(new ApiError(429, 'RATE_LIMITED', 'x', null, 'r', 42))).toContain('42');
    expect(errorMessage(new ApiError(418, 'SOMETHING_NEW', 'x', null, 'r', null))).toBe('Đã có lỗi xảy ra, vui lòng thử lại.');
    expect(errorMessage(new Error('boom'))).toBe('Đã có lỗi xảy ra, vui lòng thử lại.');
  });
});
